import CryptoKit
import Foundation

/**
 * Noise IK, from BetterRDP without its post-quantum part (ML-KEM needs iOS 26) and its pre-shared secret. So whoever records the
 * traffic today and can break X25519 one day could read it then.
 *
 * Pairing gives the initiator (the phone) the responder's (the Mac's) static public key ahead of time:
 *
 *     <- s            (known from pairing)
 *     -> e, es, s, ss (message A: the phone's static key, encrypted, and a payload)
 *     <- e, ee, se    (message B: a payload; then split)
 *
 * One round trip, both sides proved, forward secrecy. The Mac learns who is there from A and answers no stranger. A copy of an
 * older A opens too, so the Mac uses a new session only once something sealed with it has come: `Seat`.
 *
 * CryptoKit supplies every primitive. The steps are the Noise specification's, with no shortcuts.
 */
public enum NoiseError: Error, Equatable {
    /** AEAD open failed / malformed message — drop silently on the wire. */
    case authenticationFailure
    case malformedMessage
    /** Handshake used out of order. */
    case invalidState
}

/** Noise HKDF (spec §4.3): HMAC-chain, two outputs. */
private func noiseHKDF(chainingKey: Data, input: Data) -> (Data, Data) {
    let tempKey = SymmetricKey(data: HMAC<SHA256>.authenticationCode(
        for: input, using: SymmetricKey(data: chainingKey)))
    let out1 = Data(HMAC<SHA256>.authenticationCode(for: Data([0x01]), using: tempKey))
    var second = out1
    second.append(0x02)
    let out2 = Data(HMAC<SHA256>.authenticationCode(for: second, using: tempKey))
    return (out1, out2)
}

/** Noise nonce → ChaChaPoly: 4 zero bytes then the 64-bit counter, little-endian. */
private func noiseNonce(_ counter: UInt64) -> ChaChaPoly.Nonce {
    var bytes = Data(count: 4)
    withUnsafeBytes(of: counter.littleEndian) { bytes.append(contentsOf: $0) }
    // 12 bytes by construction — force-try is safe.
    return try! ChaChaPoly.Nonce(data: bytes)
}

/**
 * CipherState (spec §5.1): a key + nonce counter. Post-split, one per
 * direction — see SecureSession for the transport wrapper with replay
 * protection.
 */
struct NoiseCipherState {
    var key: SymmetricKey?
    var nonce: UInt64 = 0

    mutating func encrypt(ad: Data, plaintext: Data) throws -> Data {
        guard let key else { return plaintext }
        let sealed = try ChaChaPoly.seal(
            plaintext, using: key, nonce: noiseNonce(nonce), authenticating: ad)
        nonce += 1
        return sealed.ciphertext + sealed.tag
    }

    mutating func decrypt(ad: Data, ciphertext: Data) throws -> Data {
        guard let key else { return ciphertext }
        guard ciphertext.count >= 16 else { throw NoiseError.malformedMessage }
        let split = ciphertext.index(ciphertext.endIndex, offsetBy: -16)
        do {
            let box = try ChaChaPoly.SealedBox(
                nonce: noiseNonce(nonce),
                ciphertext: ciphertext[ciphertext.startIndex..<split],
                tag: ciphertext[split...])
            let plain = try ChaChaPoly.open(box, using: key, authenticating: ad)
            nonce += 1
            return plain
        } catch {
            throw NoiseError.authenticationFailure
        }
    }
}

/** SymmetricState (spec §5.2): chaining key + transcript hash. */
private struct NoiseSymmetricState {
    var chainingKey: Data
    var hash: Data
    var cipher = NoiseCipherState()

    init(protocolName: String) {
        let name = Data(protocolName.utf8)
        // Spec §5.2 InitializeSymmetric: a name of at most HASHLEN bytes is
        // zero-padded (the classical name is exactly 32); a longer one is hashed.
        precondition(name.count >= 32)
        hash = name.count == 32 ? name : Data(SHA256.hash(data: name))
        chainingKey = hash
    }

    mutating func mixHash(_ data: Data) {
        var input = hash
        input.append(data)
        hash = Data(SHA256.hash(data: input))
    }

    mutating func mixKey(_ input: Data) {
        let (ck, temp) = noiseHKDF(chainingKey: chainingKey, input: input)
        chainingKey = ck
        cipher = NoiseCipherState(key: SymmetricKey(data: temp))
    }

    mutating func encryptAndHash(_ plaintext: Data) throws -> Data {
        let c = try cipher.encrypt(ad: hash, plaintext: plaintext)
        mixHash(c)
        return c
    }

    mutating func decryptAndHash(_ ciphertext: Data) throws -> Data {
        let p = try cipher.decrypt(ad: hash, ciphertext: ciphertext)
        mixHash(ciphertext)
        return p
    }

    func split() -> (NoiseCipherState, NoiseCipherState) {
        let (k1, k2) = noiseHKDF(chainingKey: chainingKey, input: Data())
        return (
            NoiseCipherState(key: SymmetricKey(data: k1)),
            NoiseCipherState(key: SymmetricKey(data: k2))
        )
    }
}

/**
 * The IK handshake, one side. Initiator = the phone (knows the Mac's static
 * key from pairing); responder = the Mac.
 *
 * Usage:
 *   initiator: writeMessageA(payload:) → send → readMessageB(_:) → session
 *   responder: readMessageA(_:) → inspect initiator static (authorize!) →
 *              writeMessageB(payload:) → session
 */
public struct NoiseHandshake {
    public static let protocolName = "Noise_IK_25519_ChaChaPoly_SHA256"
    /** Message A: e(32) ‖ enc(s)(48) ‖ enc(payload)(≥16).  */
    public static let messageAOverhead = 32 + 48 + 16
    /** Message B: e(32) ‖ enc(payload)(≥16).  */
    public static let messageBOverhead = 32 + 16

    public enum Role { case initiator, responder }

    private var symmetric: NoiseSymmetricState
    private let role: Role
    private let localStatic: Curve25519.KeyAgreement.PrivateKey
    private var localEphemeral: Curve25519.KeyAgreement.PrivateKey?
    /** Responder static (initiator: from pairing; responder: own pub). */
    private var remoteStatic: Data?
    private var remoteEphemeral: Data?
    private var done = false

    /** The peer's static public key — the responder reads it out of msg A
        and MUST check it against the authorized-peers list before replying. */
    public private(set) var remoteStaticKey: Data?

    public init(
        role: Role,
        localStatic: Curve25519.KeyAgreement.PrivateKey,
        remoteStatic: Data? = nil,
        prologue: Data = Data()
    ) {
        self.role = role
        self.localStatic = localStatic
        self.remoteStatic = remoteStatic
        symmetric = NoiseSymmetricState(protocolName: Self.protocolName)
        symmetric.mixHash(prologue)
        // IK pre-message "<- s": the responder's static public key.
        switch role {
        case .initiator:
            precondition(remoteStatic != nil, "IK initiator needs the responder's static key")
            symmetric.mixHash(remoteStatic!)
        case .responder:
            symmetric.mixHash(localStatic.publicKey.rawRepresentation)
        }
    }

    private func dh(
        _ priv: Curve25519.KeyAgreement.PrivateKey, _ pubData: Data
    ) throws -> Data {
        guard let pub = try? Curve25519.KeyAgreement.PublicKey(rawRepresentation: pubData)
        else { throw NoiseError.malformedMessage }
        guard let shared = try? priv.sharedSecretFromKeyAgreement(with: pub)
        else { throw NoiseError.authenticationFailure }
        return shared.withUnsafeBytes { Data($0) }
    }

    // MARK: - Message A:  -> e, es, s, ss

    /** Initiator only. */
    public mutating func writeMessageA(payload: Data) throws -> Data {
        guard role == .initiator, localEphemeral == nil, let rs = remoteStatic
        else { throw NoiseError.invalidState }
        let e = Curve25519.KeyAgreement.PrivateKey()
        localEphemeral = e
        var message = e.publicKey.rawRepresentation
        symmetric.mixHash(e.publicKey.rawRepresentation)
        try symmetric.mixKey(dh(e, rs))  // es
        message.append(try symmetric.encryptAndHash(localStatic.publicKey.rawRepresentation))
        try symmetric.mixKey(dh(localStatic, rs))  // ss
        message.append(try symmetric.encryptAndHash(payload))
        return message
    }

    /** Responder only. Returns the initiator's payload; after this,
        `remoteStaticKey` identifies the peer — AUTHORIZE before writing B. */
    public mutating func readMessageA(_ message: Data) throws -> Data {
        guard role == .responder, remoteEphemeral == nil else { throw NoiseError.invalidState }
        guard message.count >= Self.messageAOverhead
        else { throw NoiseError.malformedMessage }
        let base = message.startIndex
        let e = Data(message[base..<base + 32])
        remoteEphemeral = e
        symmetric.mixHash(e)
        try symmetric.mixKey(dh(localStatic, e))  // es
        let encStatic = Data(message[(base + 32)..<(base + 80)])
        let rs = try symmetric.decryptAndHash(encStatic)
        remoteStatic = rs
        remoteStaticKey = rs
        try symmetric.mixKey(dh(localStatic, rs))  // ss
        let sealedPayload = Data(message[(base + 80)...])
        return try symmetric.decryptAndHash(sealedPayload)
    }

    // MARK: - Message B:  <- e, ee, se

    /** Responder only (after readMessageA + authorization). */
    public mutating func writeMessageB(payload: Data) throws -> (Data, SecureSession) {
        guard role == .responder, let re = remoteEphemeral, let rs = remoteStatic, !done
        else { throw NoiseError.invalidState }
        let e = Curve25519.KeyAgreement.PrivateKey()
        var message = e.publicKey.rawRepresentation
        symmetric.mixHash(e.publicKey.rawRepresentation)
        try symmetric.mixKey(dh(e, re))  // ee
        try symmetric.mixKey(dh(e, rs))  // se
        message.append(try symmetric.encryptAndHash(payload))
        done = true
        let (initiatorSends, responderSends) = symmetric.split()
        return (message, SecureSession(send: responderSends, receive: initiatorSends))
    }

    /** Initiator only. Returns (responder payload, transport session). */
    public mutating func readMessageB(_ message: Data) throws -> (Data, SecureSession) {
        guard role == .initiator, let le = localEphemeral, !done
        else { throw NoiseError.invalidState }
        guard message.count >= Self.messageBOverhead
        else { throw NoiseError.malformedMessage }
        let base = message.startIndex
        let re = Data(message[base..<base + 32])
        symmetric.mixHash(re)
        try symmetric.mixKey(dh(le, re))  // ee
        try symmetric.mixKey(dh(localStatic, re))  // se
        let payload = try symmetric.decryptAndHash(Data(message[(base + 32)...]))
        done = true
        let (initiatorSends, responderSends) = symmetric.split()
        return (payload, SecureSession(send: initiatorSends, receive: responderSends))
    }
}
