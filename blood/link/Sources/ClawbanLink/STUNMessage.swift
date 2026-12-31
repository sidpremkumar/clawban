import Foundation

/**
 * STUNMessage — minimal RFC 5389 binding request/response codec.
 *
 * Just enough STUN to learn our public `ip:port` as a NAT sees it: build a
 * binding request, parse XOR-MAPPED-ADDRESS (or legacy MAPPED-ADDRESS) out
 * of the success response. No auth, no ICE, no TCP — the dial ladder
 * (NETWORKING.md §3) needs exactly one question answered per socket:
 * "what does the outside world call this endpoint?"
 *
 * Platform-neutral on purpose: the Mac uses it to publish its endpoint; the
 * phone will use the same codec on its tile socket for its half of the
 * hole punch.
 */
public enum STUNMessage {
    public static let magicCookie: UInt32 = 0x2112_A442
    /** Binding request/success message types. */
    static let typeBindingRequest: UInt16 = 0x0001
    static let typeBindingSuccess: UInt16 = 0x0101
    /** Attribute types. */
    static let attrMappedAddress: UInt16 = 0x0001
    static let attrXORMappedAddress: UInt16 = 0x0020

    public struct Endpoint: Equatable {
        public let host: String
        public let port: UInt16

        public init(host: String, port: UInt16) {
            self.host = host
            self.port = port
        }
    }

    /** Fresh 12-byte transaction ID (RFC 5389 §6). */
    public static func randomTransactionID() -> Data {
        Data((0..<12).map { _ in UInt8.random(in: 0...255) })
    }

    /** A 20-byte header binding request with the given 12-byte transaction ID. */
    public static func bindingRequest(transactionID: Data) -> Data {        precondition(transactionID.count == 12)
        var message = Data(capacity: 20)
        message.appendBigEndian(typeBindingRequest)
        message.appendBigEndian(UInt16(0))  // no attributes
        message.appendBigEndian(magicCookie)
        message.append(transactionID)
        return message
    }

    /**
     * Parses a binding success response; returns the reflexive endpoint.
     * nil for anything that isn't OUR valid answer (type/cookie/txid checked —
     * a UDP socket that also carries session traffic must never misread it).
     */
    public static func parseMappedAddress(
        _ response: Data, transactionID: Data
    ) -> Endpoint? {
        guard response.count >= 20 else { return nil }
        let base = response.startIndex
        guard response.readBigEndianU16(at: base) == typeBindingSuccess,
            response.readBigEndianU32(at: base + 4) == magicCookie,
            Data(response[(base + 8)..<(base + 20)]) == transactionID
        else { return nil }
        let bodyLength = Int(response.readBigEndianU16(at: base + 2))
        guard response.count >= 20 + bodyLength else { return nil }

        var plainFallback: Endpoint?
        var cursor = base + 20
        let end = base + 20 + bodyLength
        while cursor + 4 <= end {
            let attrType = response.readBigEndianU16(at: cursor)
            let attrLength = Int(response.readBigEndianU16(at: cursor + 2))
            let valueStart = cursor + 4
            guard valueStart + attrLength <= end else { return plainFallback }
            // Address attributes: reserved(1) family(1) port(2) addr(4, IPv4).
            if (attrType == attrXORMappedAddress || attrType == attrMappedAddress),
                attrLength >= 8, response[valueStart + 1] == 0x01
            {
                var port = response.readBigEndianU16(at: valueStart + 2)
                var addr = [UInt8](response[(valueStart + 4)..<(valueStart + 8)])
                if attrType == attrXORMappedAddress {
                    port ^= UInt16(magicCookie >> 16)
                    let cookieBytes: [UInt8] = [
                        UInt8(magicCookie >> 24), UInt8((magicCookie >> 16) & 0xFF),
                        UInt8((magicCookie >> 8) & 0xFF), UInt8(magicCookie & 0xFF),
                    ]
                    for i in 0..<4 { addr[i] ^= cookieBytes[i] }
                    return Endpoint(host: addr.map(String.init).joined(separator: "."), port: port)
                }
                // Legacy MAPPED-ADDRESS: keep as fallback — some servers send
                // both, and XOR is authoritative (NATs rewrite plain ones).
                plainFallback = Endpoint(
                    host: addr.map(String.init).joined(separator: "."), port: port)
            }
            cursor = valueStart + attrLength + (4 - attrLength % 4) % 4  // 4-byte pad
        }
        return plainFallback
    }
}

extension Data {
    /** Big-endian wire helpers (STUN/NAT-PMP are network-byte-order codecs). */
    public mutating func appendBigEndian(_ value: UInt16) {
        append(UInt8(value >> 8))
        append(UInt8(value & 0xFF))
    }

    public mutating func appendBigEndian(_ value: UInt32) {
        append(UInt8(value >> 24))
        append(UInt8((value >> 16) & 0xFF))
        append(UInt8((value >> 8) & 0xFF))
        append(UInt8(value & 0xFF))
    }

    public func readBigEndianU16(at index: Index) -> UInt16 {
        UInt16(self[index]) << 8 | UInt16(self[index + 1])
    }

    public func readBigEndianU32(at index: Index) -> UInt32 {
        UInt32(self[index]) << 24 | UInt32(self[index + 1]) << 16
            | UInt32(self[index + 2]) << 8 | UInt32(self[index + 3])
    }
}
