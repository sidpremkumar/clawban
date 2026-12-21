import AVKit
import AppKit
import SwiftUI

/// What the chat needs to know about a local video before anyone presses play: a still to show, its shape and length.
struct ChatVideoInfo {
    var poster: NSImage?
    /// Width over height, as the video is shown (rotation applied).
    var aspect: CGFloat
    var duration: Double?
    var playable: Bool
    var fileSize: Int64?
}

/// Posters and shapes of local videos, read once per file version. The key carries the file's modification time and
/// size, so a video that is rendered again under the same name shows its new first frame.
@MainActor
final class ChatVideoInfoCache {
    static let shared = ChatVideoInfoCache()

    private final class Entry {
        let info: ChatVideoInfo
        init(_ info: ChatVideoInfo) { self.info = info }
    }

    private let cache: NSCache<NSString, Entry> = {
        let c = NSCache<NSString, Entry>()
        c.countLimit = 40
        return c
    }()
    private var inFlight: [String: Task<ChatVideoInfo?, Never>] = [:]

    /// nil when there's no file at `url`.
    func info(for url: URL) async -> ChatVideoInfo? {
        guard let attrs = try? FileManager.default.attributesOfItem(atPath: url.path),
              (attrs[.type] as? FileAttributeType) == .typeRegular else { return nil }
        let size = (attrs[.size] as? NSNumber)?.int64Value ?? 0
        let modified = (attrs[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
        let key = "\(url.path)#\(modified)#\(size)"
        if let hit = cache.object(forKey: key as NSString) { return hit.info }
        if let task = inFlight[key] { return await task.value }

        let task = Task.detached(priority: .userInitiated) { () -> ChatVideoInfo? in await Self.read(url, size: size) }
        inFlight[key] = task
        let info = await task.value
        inFlight[key] = nil
        if let info { cache.setObject(Entry(info), forKey: key as NSString) }
        return info
    }

    private nonisolated static func read(_ url: URL, size: Int64) async -> ChatVideoInfo {
        let asset = AVURLAsset(url: url)
        let playable = (try? await asset.load(.isPlayable)) ?? false
        guard playable else { return ChatVideoInfo(poster: nil, aspect: 16.0 / 9, duration: nil, playable: false, fileSize: size) }

        let duration = (try? await asset.load(.duration)).map(\.seconds).flatMap { $0.isFinite && $0 > 0 ? $0 : nil }
        var aspect: CGFloat = 16.0 / 9
        if let track = try? await asset.loadTracks(withMediaType: .video).first,
           let (natural, transform) = try? await track.load(.naturalSize, .preferredTransform) {
            let shown = CGRect(origin: .zero, size: natural).applying(transform)
            if shown.width > 0, shown.height > 0 { aspect = abs(shown.width / shown.height) }
        }

        var poster: NSImage?
        let generator = AVAssetImageGenerator(asset: asset)
        generator.appliesPreferredTrackTransform = true
        generator.maximumSize = CGSize(width: 1280, height: 1280)
        // A little way in: the very first frame of an edited video is often black.
        let seconds = min(1.0, (duration ?? 0) / 4)
        for time in [seconds, 0] {
            if let (cg, _) = try? await generator.image(at: CMTime(seconds: time, preferredTimescale: 600)) {
                poster = NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))
                break
            }
        }
        return ChatVideoInfo(poster: poster, aspect: aspect, duration: duration, playable: true, fileSize: size)
    }
}

/// Only one chat video plays at a time: starting one pauses the one before it.
@MainActor
enum ChatVideoPlayback {
    private static weak var current: AVPlayer?

    static func begin(_ player: AVPlayer) {
        if let current, current !== player { current.pause() }
        current = player
        player.play()
    }
}

/// AVKit's player with its own inline controls (play, scrub, volume, full screen).
private struct ChatVideoPlayerView: NSViewRepresentable {
    var player: AVPlayer

    func makeNSView(context: Context) -> AVPlayerView {
        let view = AVPlayerView()
        view.controlsStyle = .inline
        view.showsFullScreenToggleButton = true
        view.updatesNowPlayingInfoCenter = false
        view.player = player
        return view
    }

    func updateNSView(_ view: AVPlayerView, context: Context) {
        if view.player !== player { view.player = player }
    }

    static func dismantleNSView(_ view: AVPlayerView, coordinator: ()) {
        view.player?.pause()
        view.player = nil
    }
}

/// A video inside a chat message (local file or remote URL): a still with a play button that turns into a player
/// in place when clicked.
struct ChatVideoView: View {
    var video: RichVideo
    var maxWidth: CGFloat = 640
    var maxHeight: CGFloat = 400

    @State private var info: ChatVideoInfo?
    @State private var infoFor: RichVideo?
    @State private var missing = false
    @State private var player: AVPlayer?
    @State private var hovering = false

    private var shownInfo: ChatVideoInfo? { infoFor == video ? info : nil }

    private var localURL: URL? {
        if case .local(let url) = video.source { return url }
        return nil
    }

    private var title: String {
        if !video.alt.isEmpty { return video.alt }
        let name = video.source.url.lastPathComponent
        return name.isEmpty ? "Video" : name
    }

    /// Width over height, kept sane for the odd file (a banner, a phone clip).
    private var aspect: CGFloat { min(max(shownInfo?.aspect ?? 16.0 / 9, 0.45), 2.8) }

    /// The widest the video may be, so that it is no taller than `maxHeight`.
    private var width: CGFloat { min(maxWidth, maxHeight * aspect) }

    var body: some View {
        Group {
            if missing {
                unavailable("Video file missing", detail: video.source.url.path, canOpen: false)
            } else if let shown = shownInfo, !shown.playable {
                unavailable("Can't play this format here", detail: video.source.url.path, canOpen: localURL != nil)
            } else {
                stage
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .task(id: video) {
            let target = video
            player = nil
            missing = false
            guard case .local(let url) = target.source else {
                info = nil
                infoFor = nil
                return
            }
            let result = await ChatVideoInfoCache.shared.info(for: url)
            guard !Task.isCancelled else { return }
            info = result
            infoFor = result == nil ? nil : target
            missing = result == nil
        }
        .onDisappear { player?.pause() }
    }

    /// The still (or the player) at the video's own shape, rounded like the chat's images.
    private var stage: some View {
        Color.black
            .aspectRatio(aspect, contentMode: .fit)
            .frame(maxWidth: width)
            .overlay {
                if let player {
                    ChatVideoPlayerView(player: player)
                } else {
                    poster
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: DS.Radius.md))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
            .contextMenu { menu }
            .accessibilityLabel(title)
    }

    private var poster: some View {
        Button(action: play) {
            ZStack {
                if let image = shownInfo?.poster {
                    Image(nsImage: image).resizable().scaledToFill()
                } else {
                    Theme.card
                }
                Image(systemName: "play.fill")
                    .uiFont(size: 17, weight: .semibold)
                    .foregroundStyle(.white)
                    .frame(width: 46, height: 46)
                    .background(Circle().fill(.black.opacity(hovering ? 0.72 : 0.55)))
                    .overlay(Circle().strokeBorder(.white.opacity(0.35), lineWidth: 0.75))
                    .scaleEffect(hovering ? 1.06 : 1)
                    .animation(.easeOut(duration: 0.12), value: hovering)
            }
            .overlay(alignment: .bottomLeading) { caption }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help("Play \(title)")
        .accessibilityHint("Plays the video here")
    }

    private var caption: some View {
        Text(captionText)
            .dsFont(.meta, tabular: true)
            .foregroundStyle(.white)
            .lineLimit(1)
            .truncationMode(.middle)
            .padding(.horizontal, 8)
            .padding(.vertical, 4)
            .background(.black.opacity(0.55), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
            .padding(7)
    }

    private var captionText: String {
        var parts = [title]
        if let seconds = shownInfo?.duration { parts.append(Self.clock(seconds)) }
        if let bytes = shownInfo?.fileSize, bytes > 0 {
            parts.append(ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file))
        }
        return parts.joined(separator: " · ")
    }

    @ViewBuilder private var menu: some View {
        if let url = localURL {
            Button("Open in Default Player") { NSWorkspace.shared.open(url) }
            Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([url]) }
            Button("Copy Path") { ChatLinkCopy.copy(url.path) }
        } else {
            Button("Open in Browser") { NSWorkspace.shared.open(video.source.url) }
            Button("Copy Link") { ChatLinkCopy.copy(video.source.url.absoluteString) }
        }
    }

    private func unavailable(_ message: String, detail: String, canOpen: Bool) -> some View {
        HStack(spacing: 8) {
            Label(message, systemImage: "video.slash")
                .dsFont(.meta)
                .foregroundStyle(Theme.textFaint)
                .help(detail)
            if canOpen, let url = localURL {
                Button("Open") { NSWorkspace.shared.open(url) }
                    .buttonStyle(.link)
                    .dsFont(.meta)
                Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([url]) }
                    .buttonStyle(.link)
                    .dsFont(.meta)
            }
        }
    }

    private func play() {
        let player = AVPlayer(url: video.source.url)
        self.player = player
        ChatVideoPlayback.begin(player)
    }

    /// `1:42`, or `1:02:03` for a long one.
    static func clock(_ seconds: Double) -> String {
        let total = Int(seconds.rounded())
        let (h, m, s) = (total / 3600, total / 60 % 60, total % 60)
        return h > 0 ? String(format: "%d:%02d:%02d", h, m, s) : String(format: "%d:%02d", m, s)
    }
}
