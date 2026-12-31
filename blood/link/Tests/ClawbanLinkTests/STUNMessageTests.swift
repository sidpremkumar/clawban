import Foundation
import Testing

@testable import ClawbanLink

/** U36 — STUN binding codec (RFC 5389 subset). */
@Suite struct STUNMessageTests {
    let txid = Data((0..<12).map { UInt8($0) })

    @Test func bindingRequestShape() {
        let request = STUNMessage.bindingRequest(transactionID: txid)
        #expect(request.count == 20)
        #expect(request.readBigEndianU16(at: 0) == 0x0001)  // binding request
        #expect(request.readBigEndianU16(at: 2) == 0)  // no attributes
        #expect(request.readBigEndianU32(at: 4) == STUNMessage.magicCookie)
        #expect(Data(request[8..<20]) == txid)
    }

    /** Craft a binding success with XOR-MAPPED-ADDRESS 203.0.113.7:54321. */
    func successResponse(
        txid: Data, attrType: UInt16, xored: Bool, port: UInt16 = 54321,
        ip: [UInt8] = [203, 0, 113, 7]
    ) -> Data {
        var attr = Data()
        attr.appendBigEndian(attrType)
        attr.appendBigEndian(UInt16(8))
        attr.append(0)  // reserved
        attr.append(1)  // IPv4
        let cookie = STUNMessage.magicCookie
        attr.appendBigEndian(xored ? port ^ UInt16(cookie >> 16) : port)
        let cookieBytes: [UInt8] = [
            UInt8(cookie >> 24), UInt8((cookie >> 16) & 0xFF),
            UInt8((cookie >> 8) & 0xFF), UInt8(cookie & 0xFF),
        ]
        for i in 0..<4 { attr.append(xored ? ip[i] ^ cookieBytes[i] : ip[i]) }

        var message = Data()
        message.appendBigEndian(UInt16(0x0101))  // binding success
        message.appendBigEndian(UInt16(attr.count))
        message.appendBigEndian(cookie)
        message.append(txid)
        message.append(attr)
        return message
    }

    @Test func parsesXORMappedAddress() {
        let response = successResponse(txid: txid, attrType: 0x0020, xored: true)
        let endpoint = STUNMessage.parseMappedAddress(response, transactionID: txid)
        #expect(endpoint == STUNMessage.Endpoint(host: "203.0.113.7", port: 54321))
    }

    @Test func fallsBackToPlainMappedAddress() {
        let response = successResponse(txid: txid, attrType: 0x0001, xored: false)
        let endpoint = STUNMessage.parseMappedAddress(response, transactionID: txid)
        #expect(endpoint == STUNMessage.Endpoint(host: "203.0.113.7", port: 54321))
    }

    @Test func rejectsWrongTransactionID() {
        let response = successResponse(txid: txid, attrType: 0x0020, xored: true)
        let wrong = Data((0..<12).map { UInt8($0 + 1) })
        #expect(STUNMessage.parseMappedAddress(response, transactionID: wrong) == nil)
    }

    @Test func rejectsNonSTUNGarbage() {
        #expect(STUNMessage.parseMappedAddress(Data([0x70, 0x64]), transactionID: txid) == nil)
        var wrongCookie = successResponse(txid: txid, attrType: 0x0020, xored: true)
        wrongCookie[5] ^= 0xFF
        #expect(STUNMessage.parseMappedAddress(wrongCookie, transactionID: txid) == nil)
    }

    @Test func skipsUnknownAttributesAndPadding() {
        // Unknown attribute (5 bytes value → 3 pad) BEFORE the XOR address.
        var unknown = Data()
        unknown.appendBigEndian(UInt16(0x8022))  // SOFTWARE
        unknown.appendBigEndian(UInt16(5))
        unknown.append(contentsOf: [UInt8]("stun!".utf8))
        unknown.append(contentsOf: [0, 0, 0])  // pad to 4

        let inner = successResponse(txid: txid, attrType: 0x0020, xored: true)
        let attrs = unknown + inner[20...]
        var message = Data()
        message.appendBigEndian(UInt16(0x0101))
        message.appendBigEndian(UInt16(attrs.count))
        message.appendBigEndian(STUNMessage.magicCookie)
        message.append(txid)
        message.append(attrs)
        let endpoint = STUNMessage.parseMappedAddress(message, transactionID: txid)
        #expect(endpoint == STUNMessage.Endpoint(host: "203.0.113.7", port: 54321))
    }
}
