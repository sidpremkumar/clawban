import CryptoKit
import Foundation

/**
 * SecureSession — post-handshake datagram sealing .
 *
 * Wraps EVERY UDP datagram uniformly, as the last step before sendto and the
 * first after recvfrom — the transport above (ControlChannel, tile fragments,
 * input lane) neither knows nor cares:
 *
 *     0x45 'E' | counter (8 B, big-endian) | ChaChaPoly(ciphertext ‖ tag)
 *
 * 25 bytes of overhead per datagram. The counter IS the AEAD nonce (never
 * reused by construction — the send path is monotonic) and rides in the
 * clear so the receiver can decrypt out-of-order arrivals; tampering with
 * it fails the tag, because the nonce participates in the AEAD.
 *
 * REPLAY: UDP reorders, so exact-once can't be a simple high-water mark.
 * Standard sliding window (WireGuard/IPsec shape): accept if newer than the
 * window's leading edge, or inside the window and not yet seen. Window 1024 —
 * U43 multipath makes cross-path reorder real (a standby-flow datagram via
 * the relay races the primary's ~900 datagram/s video stream; 128 counters
 * was ~150 ms of slack, less than one cellular RTT). NACK/RTX resends are
 * NEW datagrams with NEW counters, so they don't fight the window.
 *
 * Sessions are cheap value types created by the handshake split; a reattach
 * (new epoch + new handshake) replaces the whole session — there is no rekey
 * machinery to get wrong.
 */
public struct SecureSession {
    public static let header: UInt8 = 0x45
    /** Header (1 + 8) + AEAD tag (16). */
    public static let overhead = 9 + 16

    var send: NoiseCipherState
    var receive: NoiseCipherState

    /** Replay window: highest counter accepted + seen-bitmap for the
        `windowBits` counters below it (bit i = leadingEdge - i seen). */
    private static let windowWords = 16  // 1024 bits
    private static let windowBits = UInt64(windowWords * 64)
    private var leadingEdge: UInt64 = 0
    /** Packets accepted so far; with `highestReceived`, the path's exact loss (`LossMeter`). */
    public private(set) var receivedCount: UInt64 = 0
    /** Packets the other end had sent when it sent the newest one received. */
    public var highestReceived: UInt64 { acceptedAny ? leadingEdge + 1 : 0 }
    private var window = [UInt64](repeating: 0, count: SecureSession.windowWords)
    private var acceptedAny = false

    init(send: NoiseCipherState, receive: NoiseCipherState) {
        self.send = send
        self.receive = receive
    }

    /** Seal one outgoing datagram. */
    public mutating func seal(_ plaintext: Data) throws -> Data {
        let counter = send.nonce  // encrypt() consumes exactly this nonce
        var out = Data(capacity: plaintext.count + Self.overhead)
        out.append(Self.header)
        withUnsafeBytes(of: counter.bigEndian) { out.append(contentsOf: $0) }
        // The header (type + counter) is the AD: moving a ciphertext under a
        // different counter (= different nonce) can't even be attempted.
        out.append(try send.encrypt(ad: out, plaintext: plaintext))
        return out
    }

    /** The number of the packet opened last: which of two packets was sent first. */
    public private(set) var lastOpened: UInt64 = 0

    /**
     * Open one incoming datagram. Returns nil for non-secure/malformed/
     * tampered/replayed datagrams — the caller drops silently (port scanners
     * and injected garbage produce no observable behavior).
     */
    public mutating func open(_ datagram: Data) -> Data? {
        guard datagram.count >= Self.overhead, datagram.first == Self.header else { return nil }
        let base = datagram.startIndex
        var counter: UInt64 = 0
        for i in 0..<8 { counter = counter << 8 | UInt64(datagram[base + 1 + i]) }
        guard mayAccept(counter) else { return nil }
        var cipher = receive
        cipher.nonce = counter
        guard
            let plain = try? cipher.decrypt(
                ad: Data(datagram[base..<base + 9]),
                ciphertext: Data(datagram[(base + 9)...]))
        else { return nil }
        markSeen(counter)
        receivedCount += 1
        lastOpened = counter
        return plain
    }

    // MARK: - Replay window

    private func mayAccept(_ counter: UInt64) -> Bool {
        if !acceptedAny || counter > leadingEdge { return true }
        let age = leadingEdge - counter
        guard age < Self.windowBits else { return false }  // older than the window: reject
        return !seen(age: age)
    }

    private func seen(age: UInt64) -> Bool {
        window[Int(age / 64)] & (1 << (age % 64)) != 0
    }

    private mutating func markSeen(_ counter: UInt64) {
        if !acceptedAny {
            acceptedAny = true
            leadingEdge = counter
            window = [UInt64](repeating: 0, count: Self.windowWords)
            window[0] = 1  // age 0 = the edge itself
            return
        }
        if counter > leadingEdge {
            let shift = counter - leadingEdge
            if shift >= Self.windowBits {
                window = [UInt64](repeating: 0, count: Self.windowWords)
            } else {
                // Shift the whole bitmap toward older ages by `shift` bits.
                let wordShift = Int(shift / 64)
                let bitShift = Int(shift % 64)
                var shifted = [UInt64](repeating: 0, count: Self.windowWords)
                for i in stride(from: Self.windowWords - 1, through: wordShift, by: -1) {
                    var word = window[i - wordShift] << bitShift
                    if bitShift > 0, i - wordShift > 0 {
                        word |= window[i - wordShift - 1] >> (64 - bitShift)
                    }
                    shifted[i] = word
                }
                window = shifted
            }
            window[0] |= 1
            leadingEdge = counter
        } else {
            let age = leadingEdge - counter
            window[Int(age / 64)] |= 1 << (age % 64)
        }
    }
}
