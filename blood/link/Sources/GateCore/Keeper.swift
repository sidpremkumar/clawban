import ClawbanLink
import Foundation

/// This Mac's key and the phones that were let in, in `phones.json` of the data folder, which only the user can read. Another program of
/// the user's could read it too, as it could the boards beside it.
public struct Keeper {
    struct Kept: Codable { let v: Int, key: Data, phones: [Phone] }
    public enum Failed: Error { case unreadable, unsaved }

    let path: String
    public let key: Data
    public private(set) var phones: [Phone]

    /// A file that can't be read stays as it is: with a new key each phone would have to be paired anew.
    public init(folder: String) throws {
        path = folder + "/phones.json"
        guard FileManager.default.fileExists(atPath: path) else {
            (key, phones) = (MacLink.newKey(), [])
            return
        }
        guard let data = FileManager.default.contents(atPath: path), let kept = try? JSONDecoder().decode(Kept.self, from: data), kept.v == 1, kept.key.count == 32
        else { throw Failed.unreadable }
        (key, phones) = (kept.key, kept.phones)
    }

    /// Nothing is written before there is a phone.
    public mutating func keeps(_ new: [Phone]) throws {
        let sorted = new.sorted { $0.key.lexicographicallyPrecedes($1.key) }
        guard sorted != phones else { return }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        guard let data = try? encoder.encode(Kept(v: 1, key: key, phones: sorted)) else { throw Failed.unsaved }
        let beside = path + ".new"
        unlink(beside)
        let fd = open(beside, O_CREAT | O_EXCL | O_WRONLY | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard fd >= 0 else { throw Failed.unsaved }
        let wrote = data.withUnsafeBytes { write(fd, $0.baseAddress, $0.count) } == data.count && fcntl(fd, F_FULLFSYNC) != -1
        close(fd)
        guard wrote, rename(beside, path) == 0 else { unlink(beside); throw Failed.unsaved }
        phones = sorted
    }
}
