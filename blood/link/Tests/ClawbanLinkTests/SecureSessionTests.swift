import CryptoKit
import Foundation
import Testing

@testable import ClawbanLink

/**
 * Noise IK handshake + SecureSession datagram sealing.
 * The entire crypto layer is exercised in-memory: this is the no-phone unit.
 */
@Suite struct SecureSessionTests {
    /** Paired parties: initiator (phone) knows responder's (Mac's) static key. */
    func handshakePair() throws -> (SecureSession, SecureSession) {
        let macKey = Curve25519.KeyAgreement.PrivateKey()
        let phoneKey = Curve25519.KeyAgreement.PrivateKey()
        var phone = NoiseHandshake(
            role: .initiator, localStatic: phoneKey,
            remoteStatic: macKey.publicKey.rawRepresentation)
        var mac = NoiseHandshake(role: .responder, localStatic: macKey)

        let a = try phone.writeMessageA(payload: Data("hello".utf8))
        let helloPayload = try mac.readMessageA(a)
        #expect(helloPayload == Data("hello".utf8))
        // The responder identifies the peer BEFORE replying (authorization).
        #expect(mac.remoteStaticKey == phoneKey.publicKey.rawRepresentation)

        let (b, macSession) = try mac.writeMessageB(payload: Data("ack".utf8))
        let (ackPayload, phoneSession) = try phone.readMessageB(b)
        #expect(ackPayload == Data("ack".utf8))
        return (phoneSession, macSession)
    }

    @Test func handshakeCompletesAndSessionsInterop() throws {
        var (phone, mac) = try handshakePair()
        // Both directions, multiple datagrams.
        for i in 0..<50 {
            let msg = Data("tile-\(i)".utf8)
            let sealed = try phone.seal(msg)
            #expect(mac.open(sealed) == msg)
            let reply = Data("ack-\(i)".utf8)
            #expect(phone.open(try mac.seal(reply)) == reply)
        }
    }

    @Test func sealedDatagramIsOpaqueAndSized() throws {
        var (phone, _) = try handshakePair()
        let plain = Data(repeating: 0x41, count: 1100)
        let sealed = try phone.seal(plain)
        #expect(sealed.count == plain.count + SecureSession.overhead)  // 25 B
        #expect(!sealed.dropFirst(9).starts(with: [0x41, 0x41, 0x41, 0x41]))
    }

    @Test func tamperedDatagramIsDropped() throws {
        var (phone, mac) = try handshakePair()
        var sealed = try phone.seal(Data("click".utf8))
        sealed[sealed.count - 1] ^= 0xFF  // flip a ciphertext bit
        #expect(mac.open(sealed) == nil)
        var counterTamper = try phone.seal(Data("click".utf8))
        counterTamper[5] ^= 0x01  // flip a counter bit (nonce is in the AD)
        #expect(mac.open(counterTamper) == nil)
    }

    @Test func replayedDatagramIsDropped() throws {
        var (phone, mac) = try handshakePair()
        let sealed = try phone.seal(Data("input seq 7".utf8))
        #expect(mac.open(sealed) != nil)
        #expect(mac.open(sealed) == nil)  // exact replay
    }

    @Test func reorderedDatagramsWithinWindowAreAccepted() throws {
        var (phone, mac) = try handshakePair()
        let sealed = (0..<10).map { try! phone.seal(Data("m\($0)".utf8)) }
        // Arrival order 9 first, then the rest — all must decrypt once.
        #expect(mac.open(sealed[9]) == Data("m9".utf8))
        for i in 0..<9 { #expect(mac.open(sealed[i]) == Data("m\(i)".utf8)) }
        // ...and none of them twice.
        for i in 0..<10 { #expect(mac.open(sealed[i]) == nil) }
    }

    @Test func datagramOlderThanWindowIsDropped() throws {
        var (phone, mac) = try handshakePair()
        let ancient = try phone.seal(Data("first".utf8))  // counter 0
        for i in 0..<1100 {  // advance the edge past window depth (1024)
            _ = mac.open(try phone.seal(Data("m\(i)".utf8)))
        }
        #expect(mac.open(ancient) == nil)
    }

    /** cross-path reorder — a datagram delayed by hundreds of counters
        (standby flow racing the primary's video stream) must still open. */
    @Test func deepReorderWithinWindowIsAccepted() throws {
        var (phone, mac) = try handshakePair()
        let delayed = try phone.seal(Data("standby echo".utf8))  // counter 0
        for i in 0..<900 {  // less than window depth (1024)
            _ = mac.open(try phone.seal(Data("m\(i)".utf8)))
        }
        #expect(mac.open(delayed) != nil)
        #expect(mac.open(delayed) == nil)  // still exactly-once
    }

    @Test func wrongResponderKeyFailsHandshake() throws {
        let macKey = Curve25519.KeyAgreement.PrivateKey()
        let imposter = Curve25519.KeyAgreement.PrivateKey()
        let phoneKey = Curve25519.KeyAgreement.PrivateKey()
        // Phone paired with the REAL Mac; imposter answers the dial.
        var phone = NoiseHandshake(
            role: .initiator, localStatic: phoneKey,
            remoteStatic: macKey.publicKey.rawRepresentation)
        var evil = NoiseHandshake(role: .responder, localStatic: imposter)
        let a = try phone.writeMessageA(payload: Data())
        // The imposter can't even read message A (es uses the real static).
        #expect(throws: NoiseError.authenticationFailure) { try evil.readMessageA(a) }
    }

    @Test func responderSeesInitiatorIdentityBeforeReplying() throws {
        // An UNPAIRED phone completes message A fine — the responder's job is
        // to check remoteStaticKey against its peer list and go silent.
        let macKey = Curve25519.KeyAgreement.PrivateKey()
        let stranger = Curve25519.KeyAgreement.PrivateKey()
        var phone = NoiseHandshake(
            role: .initiator, localStatic: stranger,
            remoteStatic: macKey.publicKey.rawRepresentation)
        var mac = NoiseHandshake(role: .responder, localStatic: macKey)
        _ = try mac.readMessageA(try phone.writeMessageA(payload: Data()))
        #expect(mac.remoteStaticKey == stranger.publicKey.rawRepresentation)
        #expect(mac.remoteStaticKey != macKey.publicKey.rawRepresentation)
    }

    @Test func garbageAndCrossSessionDatagramsAreDropped() throws {
        var (_, mac) = try handshakePair()
        #expect(mac.open(Data([0x45, 0, 0, 0])) == nil)  // truncated
        #expect(mac.open(Data(repeating: 0xAB, count: 64)) == nil)  // noise
        // A datagram sealed under a DIFFERENT session (new handshake = new keys).
        var (otherPhone, _) = try handshakePair()
        #expect(mac.open(try otherPhone.seal(Data("stale".utf8))) == nil)
    }
}
