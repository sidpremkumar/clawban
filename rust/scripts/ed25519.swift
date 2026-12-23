// Ed25519 checks the release scripts need and macOS has no command for. It never prints a private key.
//
//   swift ed25519.swift public <key file>                          the public half, base64
//   swift ed25519.swift manifest-public <key file>                 the same, but only for a key that can sign manifests
//   swift ed25519.swift verify <public key> <signature> <file>     exits 1 unless the signature is right
//
// A key file is base64 of the 32-byte seed (rune-update-sign keygen, Sparkle's generate_keys -x), or of Sparkle's older
// 96-byte form, which ends in the public key. rune-update-sign needs the seed. The older form only has what was derived
// from it, so there is no way to convert one: `manifest-public` refuses it.
import CryptoKit
import Foundation

func fail(_ why: String) -> Never {
    FileHandle.standardError.write(Data("error: \(why)\n".utf8))
    exit(1)
}

func publicKey(ofFile path: String, signsManifests: Bool = false) -> Data {
    guard let text = try? String(contentsOfFile: path, encoding: .utf8) else { fail("can't read \(path)") }
    guard let key = Data(base64Encoded: text.trimmingCharacters(in: .whitespacesAndNewlines)) else { fail("\(path) isn't base64") }
    if key.count == 96 {
        if signsManifests {
            fail("\(path) is in Sparkle's older 96-byte form, which can't sign the update manifests: they need the 32-byte seed, "
                + "and it can't be worked out from this form (rust/docs/releasing-rune.md, \"The older key form\")")
        }
        return key.suffix(32)
    }
    guard let seed = try? Curve25519.Signing.PrivateKey(rawRepresentation: key) else { fail("\(path) isn't an Ed25519 key") }
    return seed.publicKey.rawRepresentation
}

let args = Array(CommandLine.arguments.dropFirst())
switch (args.first, args.count) {
case ("public", 2):
    print(publicKey(ofFile: args[1]).base64EncodedString())
case ("manifest-public", 2):
    print(publicKey(ofFile: args[1], signsManifests: true).base64EncodedString())
case ("verify", 4):
    guard let raw = Data(base64Encoded: args[1]), let key = try? Curve25519.Signing.PublicKey(rawRepresentation: raw),
          let signature = Data(base64Encoded: args[2]), let file = try? Data(contentsOf: URL(fileURLWithPath: args[3]))
    else { fail("bad key, signature or file") }
    if !key.isValidSignature(signature, for: file) { fail("the signature doesn't match") }
default:
    fail("usage: ed25519.swift public <key file> | manifest-public <key file> | verify <public key> <signature> <file>")
}
