import CryptoKit
import Foundation

/// Puts a picture on a GitHub pull request, as an image in a comment or in the description.
///
/// GitHub has no API for the drag-and-drop image upload of its web editor, so the picture is committed to an orphan
/// branch (`clawban-assets`, which holds nothing but images, so no workflow ever runs on it) and the comment links to it
/// with `?raw=true`, which renders for anyone who can see the repo, private ones included. Needs `gh`, signed in.
enum PRImages {
    static let assetsBranch = "clawban-assets"
    static let sizeLimit = 8_000_000
    /// Marks the block appended to a description, so a second picture goes under the same heading.
    static let descriptionMarker = "<!-- clawban-images -->"

    enum Placement: String {
        case comment, description
    }

    struct Posted: Equatable {
        var url: String
        var markdown: String
        var placement: Placement
        var pr: String
    }

    struct Failure: LocalizedError, Equatable {
        var message: String
        var errorDescription: String? { message }
        init(_ m: String) { message = m }
    }

    /// Runs `gh` with these arguments (and stdin when given). Injected in tests so they never call the real gh.
    typealias GH = @Sendable (_ args: [String], _ stdin: Data?) async -> GHOutput

    /// The real gh: found the way the PR poller finds it, signed in or not.
    static let liveGH: GH = { args, stdin in
        guard let path = await PullRequestCache.findGH() else {
            return GHOutput(status: 127, stdout: "", stderr: "gh isn't installed. Install it (brew install gh) and run gh auth login.")
        }
        let out = await ProcessRunner.run(path, arguments: args, stdinData: stdin, timeout: 90)
        return GHOutput(status: out.timedOut ? 124 : out.status, stdout: out.stdout,
                        stderr: out.timedOut ? "gh timed out." : out.stderr)
    }

    // MARK: Pure parts

    /// "owner/repo" and the PR number from a PR URL or `owner/repo#12`. A bare repo name or number can't be uploaded
    /// to, because the commit has to name its repo.
    static func parsePR(_ raw: String) -> (repo: String, number: Int)? {
        guard case .pullRequest(let repo?, let n)? = GitHubRef.parse(raw), repo.split(separator: "/").count == 2 else { return nil }
        return (repo, n)
    }

    /// Where the picture lives on the assets branch: one folder per PR, the name carrying a hash of the picture so the
    /// same picture is stored once and a new version of it never overwrites the old one.
    static func assetPath(pr number: Int, name: String, data: Data) -> String {
        let slug = String(name.lowercased().map { $0.isLetter || $0.isNumber ? $0 : "-" }.prefix(40))
            .split(separator: "-").joined(separator: "-")
        let hash = SHA256.hash(data: data).prefix(4).map { String(format: "%02x", $0) }.joined()
        return "pr-\(number)/\(slug.isEmpty ? "image" : slug)-\(hash).png"
    }

    static func imageURL(repo: String, path: String) -> String {
        "https://github.com/\(repo)/blob/\(assetsBranch)/\(path)?raw=true"
    }

    /// `![alt](url)`, with the caption as a line above it.
    static func markdown(url: String, alt: String, caption: String?) -> String {
        let cleanAlt = alt.replacingOccurrences(of: "[", with: "(").replacingOccurrences(of: "]", with: ")")
            .replacingOccurrences(of: "\n", with: " ")
        let image = "![\(cleanAlt)](\(url))"
        let text = caption?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return text.isEmpty ? image : "\(text)\n\n\(image)"
    }

    /// The description with the picture added: under the images heading when an earlier call made one, else a new block.
    static func appending(_ block: String, toBody body: String) -> String {
        let trimmed = body.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.contains(descriptionMarker) { return trimmed + "\n\n" + block + "\n" }
        let lead = trimmed.isEmpty ? "" : trimmed + "\n\n"
        return lead + descriptionMarker + "\n## Images\n\n" + block + "\n"
    }

    // MARK: Publishing

    static func post(png: Data, name: String, alt: String, caption: String?, pr raw: String, placement: Placement,
                     gh: GH) async throws -> Posted {
        guard let (repo, number) = parsePR(raw) else {
            throw Failure("`pr` must be a pull request URL (https://github.com/owner/repo/pull/12) or owner/repo#12.")
        }
        guard png.count <= sizeLimit else {
            throw Failure("The picture is \(png.count / 1_000_000) MB; GitHub's limit for this is \(sizeLimit / 1_000_000) MB. "
                + "Use a smaller `scale`, `width` or `selector`.")
        }
        try await ensureBranch(repo: repo, gh: gh)
        let path = assetPath(pr: number, name: name, data: png)
        try await store(png, at: path, repo: repo, pr: number, gh: gh)
        let url = imageURL(repo: repo, path: path)
        let md = markdown(url: url, alt: alt, caption: caption)
        switch placement {
        case .comment:
            let out = await gh(["pr", "comment", String(number), "--repo", repo, "--body-file", "-"], Data(md.utf8))
            try ok(out, "adding the comment")
        case .description:
            let view = await gh(["pr", "view", String(number), "--repo", repo, "--json", "body", "-q", ".body"], nil)
            try ok(view, "reading the description")
            let body = appending(md, toBody: view.stdout)
            let out = await gh(["pr", "edit", String(number), "--repo", repo, "--body-file", "-"], Data(body.utf8))
            try ok(out, "updating the description")
        }
        return Posted(url: url, markdown: md, placement: placement, pr: "\(repo)#\(number)")
    }

    /// Creates the assets branch (one commit holding a README) when the repo doesn't have it yet.
    private static func ensureBranch(repo: String, gh: GH) async throws {
        let have = await gh(["api", "repos/\(repo)/git/ref/heads/\(assetsBranch)", "--silent"], nil)
        if have.status == 0 { return }
        // Only "not found" means create it: auth or network errors would fail the same way a moment later.
        guard have.stderr.contains("404") || have.stderr.localizedCaseInsensitiveContains("not found") else {
            throw Failure(explain(have, "checking the \(assetsBranch) branch"))
        }
        let readme = "Pictures Clawban attached to pull requests. Nothing here is source code."
        let tree = await gh(["api", "-X", "POST", "repos/\(repo)/git/trees", "--input", "-", "-q", ".sha"],
                            json(["tree": [["path": "README.md", "mode": "100644", "type": "blob", "content": readme]]]))
        try ok(tree, "creating the \(assetsBranch) branch")
        let commit = await gh(["api", "-X", "POST", "repos/\(repo)/git/commits", "--input", "-", "-q", ".sha"],
                              json(["message": "Start the Clawban image branch", "tree": tree.stdout.trimmed, "parents": [String]()]))
        try ok(commit, "creating the \(assetsBranch) branch")
        let ref = await gh(["api", "-X", "POST", "repos/\(repo)/git/refs", "--input", "-", "--silent"],
                           json(["ref": "refs/heads/\(assetsBranch)", "sha": commit.stdout.trimmed]))
        // Someone else made it between our check and now: fine.
        if ref.status != 0, !ref.stderr.contains("already exists") { try ok(ref, "creating the \(assetsBranch) branch") }
    }

    private static func store(_ png: Data, at path: String, repo: String, pr: Int, gh: GH) async throws {
        let put = await gh(["api", "-X", "PUT", "repos/\(repo)/contents/\(path)", "--input", "-", "--silent"],
                           json(["message": "Image for #\(pr)", "content": png.base64EncodedString(), "branch": assetsBranch]))
        // The same picture was stored before (its name carries its hash): nothing to do.
        if put.status != 0, put.stderr.contains("\"sha\" wasn't supplied") || put.stderr.contains("already exists") { return }
        try ok(put, "storing the picture")
    }

    private static func json(_ object: [String: Any]) -> Data {
        (try? JSONSerialization.data(withJSONObject: object)) ?? Data()
    }

    private static func ok(_ out: GHOutput, _ doing: String) throws {
        guard out.status == 0 else { throw Failure(explain(out, doing)) }
    }

    private static func explain(_ out: GHOutput, _ doing: String) -> String {
        let line = out.stderr.trimmingCharacters(in: .whitespacesAndNewlines).split(separator: "\n").first.map(String.init) ?? ""
        return "GitHub refused while \(doing)" + (line.isEmpty ? " (gh exit \(out.status))." : ": \(String(line.prefix(240)))")
    }
}

private extension String {
    var trimmed: String { trimmingCharacters(in: .whitespacesAndNewlines) }
}
