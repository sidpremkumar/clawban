// Films a window and says whether the native views in its rows move with the rows:
//   film TITLE SECONDS OUT_DIR     while scripts/drive/play.sh windows canvas-scroll runs
// In every frame that the display showed it measures from the top of each card, which Blood draws, to the top of the blue
// frame in it, which is a Core Animation layer, or a web page in one of them. That is the same number in every frame if both moved together.
// Four successive frames in which the rows moved are saved as pictures.
import AppKit
import ScreenCaptureKit

let args = CommandLine.arguments
guard args.count == 4, let seconds = Double(args[2]) else { fatalError("film TITLE SECONDS OUT_DIR") }
let title = args[1], out = URL(fileURLWithPath: args[3])

final class Film: NSObject, SCStreamOutput {
    var frames = 0, moved = 0, saved = 0, last = -1
    var gaps: [Int: Int] = [:], moving: [Int: Int] = [:]

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        guard let info = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]],
              info.first?[.status] as? Int == SCFrameStatus.complete.rawValue, let picture = sample.imageBuffer else { return }
        CVPixelBufferLockBaseAddress(picture, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(picture, .readOnly) }
        let row = CVPixelBufferGetBytesPerRow(picture), high = CVPixelBufferGetHeight(picture)
        let base = CVPixelBufferGetBaseAddress(picture)!.assumingMemoryBound(to: UInt8.self)
        let at = { (x: Int, y: Int) in (b: Int(base[y * row + x * 4]), r: Int(base[y * row + x * 4 + 2])) }
        // Left of the blue frame there is only the card, and between two cards only the darker window.
        let card = { (y: Int) in at(44, y).b > 18 }
        var first = -1, y = 130
        while y < high - 100 {
            guard card(y), !card(y - 1) else { y += 1; continue }
            let end = (y..<high).first { !card($0) } ?? high
            if first < 0 { first = y }
            // Only cards that show whole, as the list's edge cuts others, and in them the blue frame's top and bottom line.
            let blue = (y..<end).filter { at(80, $0).b - at(80, $0).r > 20 }
            if (87...89).contains(end - y), let top = blue.first, let bottom = blue.last, bottom - top > 30 {
                gaps[top - y, default: 0] += 1
                if first != last { moving[top - y, default: 0] += 1 }
            }
            y = end
        }
        frames += 1
        if first != last { moved += 1 }
        if first != last, moved > 8, saved < 4 {
            let image = CIContext().createCGImage(CIImage(cvPixelBuffer: picture), from: CGRect(x: 0, y: high - 800, width: 900, height: 800))!
            let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])!
            saved += 1
            try! png.write(to: out.appendingPathComponent("scroll-\(saved).png"))
        }
        last = first
    }
}

_ = NSApplication.shared
var found: SCWindow?
for _ in 0..<100 where found == nil {
    found = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: false).windows
        .first { $0.title == title && $0.owningApplication?.bundleIdentifier == "dev.clawban.blood" }
    if found == nil { try await Task.sleep(for: .milliseconds(100)) }
}
guard let window = found else { fatalError("no window \(title)") }
let config = SCStreamConfiguration()
config.width = Int(window.frame.width * 2)
config.height = Int(window.frame.height * 2)
config.minimumFrameInterval = CMTime(value: 1, timescale: 120)
config.pixelFormat = kCVPixelFormatType_32BGRA
config.queueDepth = 8
config.showsCursor = false
config.ignoreShadowsSingleWindow = true
let film = Film()
let stream = SCStream(filter: SCContentFilter(desktopIndependentWindow: window), configuration: config, delegate: nil)
try stream.addStreamOutput(film, type: .screen, sampleHandlerQueue: DispatchQueue(label: "film"))
try await stream.startCapture()
try await Task.sleep(for: .seconds(seconds))
try? await stream.stopCapture()
print("\(film.frames) frames, the rows moved in \(film.moved)")
for (gap, times) in film.gaps.sorted(by: { $0.key < $1.key }) { print("blue frame \(gap) px below its card's top: \(times) times, \(film.moving[gap] ?? 0) of them just after a move") }
