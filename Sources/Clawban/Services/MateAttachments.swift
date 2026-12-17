import AppKit
import ImageIO
import UniformTypeIdentifiers

/// A file the user added to the mate composer (an image, PDF, spreadsheet, deck, anything). It is saved to
/// Clawban's attachments folder as soon as it's added, because T3's CLI can't send attachments: the message
/// carries the file's path for the agent to open.
struct ComposerImage: Identifiable, Equatable {
    var id = UUID()
    var url: URL
}

enum MateAttachments {
    /// Files found on a pasteboard (files copied in Finder, or raw image data such as a screenshot), saved to the
    /// attachments folder.
    @MainActor
    static func save(from pasteboard: NSPasteboard) -> [ComposerImage] {
        var out: [ComposerImage] = []
        let fileURLs = fileURLs(on: pasteboard)
        for url in fileURLs {
            if let saved = copy(file: url) { out.append(saved) }
        }
        if out.isEmpty, fileURLs.isEmpty {
            // Raw image data (a screenshot copied with ⌃⇧⌘4, an image copied from a browser…).
            if let data = pasteboard.data(forType: .png) {
                if let s = write(data: data, ext: "png") { out.append(s) }
            } else if let images = pasteboard.readObjects(forClasses: [NSImage.self]) as? [NSImage] {
                for img in images { if let s = save(image: img) { out.append(s) } }
            }
        }
        return out
    }

    /// The file URLs on a pasteboard, folders left out: a folder isn't a file the agent can read.
    static func fileURLs(on pasteboard: NSPasteboard) -> [URL] {
        let urls = (pasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL]) ?? []
        return urls.filter(isPlainFile)
    }

    static func canRead(_ pasteboard: NSPasteboard) -> Bool {
        if !fileURLs(on: pasteboard).isEmpty { return true }
        return NSImage.canInit(with: pasteboard)
    }

    static func isImageFile(_ url: URL) -> Bool {
        guard let type = UTType(filenameExtension: url.pathExtension) else { return false }
        return type.conforms(to: .image)
    }

    private static func isPlainFile(_ url: URL) -> Bool {
        url.isFileURL && (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) != true
    }

    /// Copies a file into the attachments folder under its own name, so the agent sees `report.pdf`, not a UUID.
    static func copy(file url: URL) -> ComposerImage? {
        guard isPlainFile(url) else { return nil }
        let dir = MateTranscript.attachmentsDir
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let dest = dir.appendingPathComponent("\(UUID().uuidString.prefix(8))-\(url.lastPathComponent)")
        do { try FileManager.default.copyItem(at: url, to: dest) } catch { return nil }
        return ComposerImage(url: dest)
    }

    static func save(image: NSImage) -> ComposerImage? {
        guard let tiff = image.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff),
              let png = rep.representation(using: .png, properties: [:]) else { return nil }
        return write(data: png, ext: "png")
    }

    static func write(data: Data, ext: String) -> ComposerImage? {
        let dir = MateTranscript.attachmentsDir
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let stamp = Date().formatted(.iso8601.year().month().day().time(includingFractionalSeconds: false))
            .replacingOccurrences(of: ":", with: "")
        let url = dir.appendingPathComponent("image-\(stamp)-\(UUID().uuidString.prefix(8)).\(ext)")
        do { try data.write(to: url) } catch { return nil }
        return ComposerImage(url: url)
    }

    /// Removes an image the user took out of the composer before sending.
    static func discard(_ image: ComposerImage) {
        guard image.url.path.hasPrefix(MateTranscript.attachmentsDir.path) else { return }
        try? FileManager.default.removeItem(at: image.url)
    }

    /// The message text sent to T3: the user's text plus one path line per file.
    static func messageText(_ text: String, images: [ComposerImage]) -> String {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !images.isEmpty else { return trimmed }
        let allImages = images.allSatisfy { isImageFile($0.url) }
        let noun = allImages ? "image" : "file"
        let body = trimmed.isEmpty ? (images.count == 1 ? "Please look at the attached \(noun)." : "Please look at the attached \(noun)s.")
            : trimmed
        return body + "\n\n" + images.map { MateTranscript.pathMarker(for: $0.url) }.joined(separator: "\n")
    }
}

/// Small, cached, downsampled thumbnails for the transcript and composer.
@MainActor
enum Thumbnails {
    private static let cache = NSCache<NSString, NSImage>()

    static func image(for url: URL, maxPixel: CGFloat = 320) -> NSImage? {
        let key = "\(url.path)#\(Int(maxPixel))" as NSString
        if let c = cache.object(forKey: key) { return c }
        guard let src = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        let opts: [CFString: Any] = [kCGImageSourceCreateThumbnailFromImageAlways: true,
                                     kCGImageSourceCreateThumbnailWithTransform: true,
                                     kCGImageSourceThumbnailMaxPixelSize: maxPixel]
        guard let cg = CGImageSourceCreateThumbnailAtIndex(src, 0, opts as CFDictionary) else { return nil }
        let img = NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))
        cache.setObject(img, forKey: key)
        return img
    }
}
