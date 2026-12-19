import AppKit
import ImageIO
import UniformTypeIdentifiers

/// A file the user added to the captain composer (an image, PDF, spreadsheet, deck, anything). It is saved to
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

    static let dropContentTypes: [UTType] = [.fileURL, .image, .audiovisualContent]

    private static func resolvedFileURL(_ url: URL) -> URL {
        guard url.isFileURL else { return url }
        return (url as NSURL).filePathURL ?? url
    }

    private static func isPlainFile(_ url: URL) -> Bool {
        let resolved = resolvedFileURL(url)
        return resolved.isFileURL && (try? resolved.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) != true
    }

    /// The filename to show in composer thumbnails, without the 8-hex collision prefix `copy(file:)` adds.
    static func displayName(for url: URL) -> String {
        let name = url.lastPathComponent
        guard name.count > 9 else { return name }
        let dash = name.index(name.startIndex, offsetBy: 8)
        if name[dash] == "-", name[..<dash].allSatisfy(\.isHexDigit) {
            return String(name[name.index(after: dash)...])
        }
        return name
    }

    /// Opens a file dialog to pick one or more files (images, video, audio, PDFs, etc.) and copies them into the
    /// attachments folder. Returns `nil` when the user cancels.
    @MainActor
    static func pickFiles() -> [ComposerImage]? {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = true
        panel.canChooseDirectories = false
        panel.prompt = "Attach"
        guard panel.runModal() == .OK else { return nil }
        return panel.urls.compactMap(copy(file:))
    }

    /// Loads dropped files or raw media from SwiftUI `.onDrop` providers into the attachments folder.
    /// Returns `true` when at least one provider can be read.
    @MainActor
    static func loadDropped(_ providers: [NSItemProvider], onAttach: @escaping @MainActor (ComposerImage) -> Void) -> Bool {
        var handled = false
        for p in providers {
            if p.canLoadObject(ofClass: URL.self) {
                handled = true
                _ = p.loadObject(ofClass: URL.self) { url, _ in
                    guard let url, let img = copy(file: url) else { return }
                    Task { @MainActor in onAttach(img) }
                }
            } else if p.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) {
                handled = true
                p.loadItem(forTypeIdentifier: UTType.fileURL.identifier, options: nil) { item, _ in
                    let url: URL? = switch item {
                    case let u as URL: u
                    case let d as Data: URL(dataRepresentation: d, relativeTo: nil)
                    case let s as String: URL(string: s)
                    default: nil
                    }
                    guard let url, let img = copy(file: url) else { return }
                    Task { @MainActor in onAttach(img) }
                }
            } else if p.hasItemConformingToTypeIdentifier(UTType.image.identifier) {
                handled = true
                let typeID = p.registeredTypeIdentifiers.first { UTType($0)?.conforms(to: .image) == true }
                    ?? UTType.image.identifier
                p.loadDataRepresentation(forTypeIdentifier: typeID) { data, _ in
                    guard let data else { return }
                    Task { @MainActor in
                        if let ns = NSImage(data: data), let img = save(image: ns) { onAttach(img) }
                    }
                }
            } else if p.hasItemConformingToTypeIdentifier(UTType.audiovisualContent.identifier) {
                handled = true
                let typeID = p.registeredTypeIdentifiers.first { UTType($0)?.conforms(to: .audiovisualContent) == true }
                    ?? UTType.audiovisualContent.identifier
                p.loadFileRepresentation(forTypeIdentifier: typeID) { url, _ in
                    guard let url, let img = copy(file: url) else { return }
                    Task { @MainActor in onAttach(img) }
                }
            }
        }
        return handled
    }

    /// Copies a file into the attachments folder under its own name, so the agent sees `report.pdf`, not a UUID.
    static func copy(file url: URL) -> ComposerImage? {
        let resolved = resolvedFileURL(url)
        guard isPlainFile(resolved) else { return nil }
        let dir = MateTranscript.attachmentsDir
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let dest = dir.appendingPathComponent("\(UUID().uuidString.prefix(8))-\(resolved.lastPathComponent)")
        do { try FileManager.default.copyItem(at: resolved, to: dest) } catch { return nil }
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
