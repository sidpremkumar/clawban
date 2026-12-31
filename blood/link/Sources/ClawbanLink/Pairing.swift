import CryptoKit
import Foundation

/// The 16 bytes by which a relay puts two sides together. It lets nobody in: all that goes through a relay is sealed. Each phone has
/// one of its own, since a relay knows one phone for each. The words before the key keep Clawban's apart from BetterRDP's.
public enum RelayToken {
    public static let length = 16

    static func own(mac: Data, phone: Data) -> Data { of("clawban-link-phone", mac + phone) }
    static func pairing(secret: Data) -> Data { of("clawban-link-pair", secret) }

    private static func of(_ words: String, _ rest: Data) -> Data {
        Data(SHA256.hash(data: Data(words.utf8) + rest).prefix(length))
    }
}

/// What the QR code on the Mac says: `clawban://link?pk=…&s=…&r=1.2.3.4:4500,…&n=Name`. The secret is good for one phone.
public struct PairingOffer: Equatable {
    public let mac: Data
    public let secret: Data
    public let relays: [Address]
    public let name: String

    public init(mac: Data, secret: Data, relays: [Address], name: String) {
        (self.mac, self.secret, self.relays, self.name) = (mac, secret, relays, name)
    }

    public static func newSecret() -> Data { SymmetricKey(size: .bits128).withUnsafeBytes { Data($0) } }

    public var url: String {
        var parts = URLComponents()
        parts.scheme = "clawban"
        parts.host = "link"
        parts.queryItems = [
            URLQueryItem(name: "pk", value: mac.base64URL), URLQueryItem(name: "s", value: secret.base64URL),
            URLQueryItem(name: "r", value: relays.map(\.description).joined(separator: ",")), URLQueryItem(name: "n", value: name),
        ]
        return parts.string ?? ""
    }

    public init?(url: String) {
        guard url.utf8.count < 2_000, let parts = URLComponents(string: url), parts.scheme == "clawban", parts.host == "link" else { return nil }
        func item(_ name: String) -> String { parts.queryItems?.first { $0.name == name }?.value ?? "" }
        let relays = item("r").split(separator: ",").compactMap { Address(String($0)) }
        guard let mac = Data(base64URL: item("pk")), mac.count == 32, let secret = Data(base64URL: item("s")), secret.count == 16, !relays.isEmpty
        else { return nil }
        self.init(mac: mac, secret: secret, relays: Array(relays.prefix(8)), name: String(item("n").prefix(100)))
    }
}

extension Data {
    var base64URL: String {
        base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }
    init?(base64URL text: String) {
        var plain = text.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        while plain.count % 4 != 0 { plain.append("=") }
        self.init(base64Encoded: plain)
    }
}
