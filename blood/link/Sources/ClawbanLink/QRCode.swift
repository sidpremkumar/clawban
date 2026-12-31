import CoreImage
import Foundation

/// A QR code as rows of 0 and 1, 1 for dark, with the light edge around it that a camera needs.
public enum QRCode {
    public static func rows(_ text: String) -> [String] {
        guard let filter = CIFilter(name: "CIQRCodeGenerator", parameters: ["inputMessage": Data(text.utf8), "inputCorrectionLevel": "M"]), let image = filter.outputImage else { return [] }
        let side = Int(image.extent.width)
        var pixels = [UInt8](repeating: 255, count: side * side * 4)
        CIContext(options: [.useSoftwareRenderer: true]).render(image, toBitmap: &pixels, rowBytes: side * 4, bounds: image.extent, format: .RGBA8, colorSpace: nil)
        let edge = 3
        let blank = String(repeating: "0", count: side + 2 * edge), beside = String(repeating: "0", count: edge)
        let inside = (0..<side).map { y in beside + (0..<side).map { x in pixels[(y * side + x) * 4] < 128 ? "1" : "0" }.joined() + beside }
        return Array(repeating: blank, count: edge) + inside + Array(repeating: blank, count: edge)
    }
}
