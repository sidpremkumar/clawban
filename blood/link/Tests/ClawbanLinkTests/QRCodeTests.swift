import CoreImage
import Testing
@testable import ClawbanLink

/// macOS itself reads back what it says.
@Test func aCodeSaysItsText() throws {
    let text = "clawban://link?pk=\(String(repeating: "A", count: 43))&s=\(String(repeating: "b", count: 22))&r=203.0.113.7:4500,203.0.113.8:4500&n=Mac"
    let rows = QRCode.rows(text)
    #expect(rows.allSatisfy { $0.count == rows.count })
    let (big, side) = (8, rows.count * 8)
    var pixels = [UInt8](repeating: 255, count: side * side)
    for (y, row) in rows.enumerated() { for (x, one) in row.enumerated() where one == "1" { for i in 0..<big { for j in 0..<big { pixels[(y * big + i) * side + x * big + j] = 0 } } } }
    let image = CIImage(bitmapData: Data(pixels), bytesPerRow: side, size: CGSize(width: side, height: side), format: .L8, colorSpace: CGColorSpaceCreateDeviceGray())
    let found = CIDetector(ofType: CIDetectorTypeQRCode, context: nil, options: nil)?.features(in: image).compactMap { ($0 as? CIQRCodeFeature)?.messageString }
    #expect(found == [text])
}
