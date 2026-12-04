import AppKit
import Foundation

/// An icon image that has been read or downloaded and checked, but not written to disk yet.
struct IconImage: Equatable {
    var data: Data
    /// png, jpg, gif or webp, from the file's magic bytes.
    var ext: String
}

/// Board icon images: validation, downloads, and the files in `AppStore.iconsDirectory`.
enum BoardIcons {
    static let maxBytes = 5 * 1024 * 1024
    static let downloadTimeout: TimeInterval = 15

    struct Failure: LocalizedError {
        var message: String
        init(_ message: String) { self.message = message }
        var errorDescription: String? { message }
    }

    // MARK: Emoji

    /// The first grapheme of `text` if it is an emoji, else nil. Plain ASCII (letters, digits, `#`) isn't.
    static func emoji(from text: String) -> String? {
        guard let first = text.trimmingCharacters(in: .whitespacesAndNewlines).first else { return nil }
        let isEmoji = first.unicodeScalars.contains { $0.value > 0x7F && $0.properties.isEmoji }
        return isEmoji ? String(first) : nil
    }

    // MARK: Validation

    /// The image type from the first bytes: png, jpg, gif or webp.
    static func sniffType(_ data: Data) -> String? {
        let b = [UInt8](data.prefix(12))
        if b.starts(with: [0x89, 0x50, 0x4E, 0x47]) { return "png" }
        if b.starts(with: [0xFF, 0xD8, 0xFF]) { return "jpg" }
        if b.starts(with: Array("GIF8".utf8)) { return "gif" }
        if b.count >= 12, b.starts(with: Array("RIFF".utf8)), Array(b[8..<12]) == Array("WEBP".utf8) { return "webp" }
        return nil
    }

    static func validate(_ data: Data) throws -> IconImage {
        guard !data.isEmpty else { throw Failure("The image is empty.") }
        guard data.count <= maxBytes else { throw Failure("The image is over 5 MB.") }
        guard let ext = sniffType(data) else { throw Failure("That isn't a PNG, JPEG, GIF or WebP image.") }
        guard NSImage(data: data) != nil else { throw Failure("The \(ext.uppercased()) image couldn't be decoded.") }
        return IconImage(data: data, ext: ext)
    }

    /// Read and check a local image file.
    static func load(fileURL: URL) throws -> IconImage {
        let values = try? fileURL.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey])
        guard values?.isRegularFile == true else { throw Failure("No image file at \(fileURL.path).") }
        if let size = values?.fileSize, size > maxBytes { throw Failure("The image is over 5 MB.") }
        let data: Data
        do { data = try Data(contentsOf: fileURL) } catch {
            throw Failure("Couldn't read \(fileURL.path): \(error.localizedDescription)")
        }
        return try validate(data)
    }

    /// An https URL from user or agent input, else an error.
    static func httpsURL(_ raw: String) throws -> URL {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let url = URL(string: trimmed), url.scheme?.lowercased() == "https", url.host?.isEmpty == false else {
            throw Failure("The image URL must start with https://.")
        }
        return url
    }

    private static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = downloadTimeout
        config.timeoutIntervalForResource = downloadTimeout
        config.httpAdditionalHeaders = ["Accept": "image/png,image/jpeg,image/gif,image/webp,image/*;q=0.8"]
        return URLSession(configuration: config)
    }()

    /// Download an https image, stopping past 5 MB.
    static func download(_ url: URL) async throws -> IconImage {
        guard url.scheme?.lowercased() == "https" else { throw Failure("The image URL must start with https://.") }
        let (bytes, response) = try await session.bytes(for: URLRequest(url: url, timeoutInterval: downloadTimeout))
        if let http = response as? HTTPURLResponse, !(200..<300).contains(http.statusCode) {
            bytes.task.cancel()
            throw Failure("Downloading the image failed (HTTP \(http.statusCode)).")
        }
        if response.url?.scheme?.lowercased() != "https" {
            bytes.task.cancel()
            throw Failure("The image URL redirected to a non-https address.")
        }
        if response.expectedContentLength > Int64(maxBytes) {
            bytes.task.cancel()
            throw Failure("The image is over 5 MB.")
        }
        var data = Data()
        for try await byte in bytes {
            data.append(byte)
            if data.count > maxBytes {
                bytes.task.cancel()
                throw Failure("The image is over 5 MB.")
            }
        }
        return try validate(data)
    }

    // MARK: Files

    /// Write the image as `<boardID>-<random6>.<ext>` and return the file name.
    static func write(_ image: IconImage, boardID: UUID, to directory: URL) throws -> String {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let alphabet = Array("abcdefghijklmnopqrstuvwxyz0123456789")
        let random = String((0..<6).map { _ in alphabet.randomElement()! })
        let name = "\(boardID.uuidString)-\(random).\(image.ext)"
        try image.data.write(to: directory.appendingPathComponent(name), options: .atomic)
        return name
    }

    /// The file for a stored name. Only the last path component is used, so names can't leave the folder.
    static func fileURL(_ fileName: String, in directory: URL) -> URL {
        directory.appendingPathComponent((fileName as NSString).lastPathComponent)
    }

    static func remove(fileName: String, in directory: URL) {
        try? FileManager.default.removeItem(at: fileURL(fileName, in: directory))
        Task { @MainActor in BoardIconCache.shared.forget(fileName) }
    }
}

/// Decoded icon images, keyed by file name (names are unique per write, so entries never go stale).
@MainActor
final class BoardIconCache {
    static let shared = BoardIconCache()
    private let images = NSCache<NSString, NSImage>()
    private let thumbnails = NSCache<NSString, NSImage>()

    func image(_ fileName: String, in directory: URL) -> NSImage? {
        if let hit = images.object(forKey: fileName as NSString) { return hit }
        guard let img = NSImage(contentsOf: BoardIcons.fileURL(fileName, in: directory)) else { return nil }
        images.setObject(img, forKey: fileName as NSString)
        return img
    }

    /// A static, resized copy (first frame for GIFs), for menus that can't host an NSImageView.
    func thumbnail(_ fileName: String, in directory: URL, size: CGFloat) -> NSImage? {
        let key = "\(fileName)@\(size)" as NSString
        if let hit = thumbnails.object(forKey: key) { return hit }
        guard let src = image(fileName, in: directory) else { return nil }
        let thumb = NSImage(size: NSSize(width: size, height: size), flipped: false) { rect in
            let s = src.size
            let scale = min(rect.width / max(s.width, 1), rect.height / max(s.height, 1))
            let w = s.width * scale, h = s.height * scale
            src.draw(in: NSRect(x: (rect.width - w) / 2, y: (rect.height - h) / 2, width: w, height: h))
            return true
        }
        thumbnails.setObject(thumb, forKey: key)
        return thumb
    }

    func forget(_ fileName: String) {
        images.removeObject(forKey: fileName as NSString)
    }
}
