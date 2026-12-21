import AppKit
import SwiftUI

/// A GitHub avatar in a circle, with the login's first letter until it loads.
struct PRAvatar: View {
    var person: PRPerson?
    var size: CGFloat = 22
    @State private var image: NSImage?

    var body: some View {
        ZStack {
            Circle().fill(Theme.cardBorder)
            if let image {
                Image(nsImage: image).resizable().scaledToFill()
            } else {
                Text(String((person?.login ?? "?").prefix(1)).uppercased())
                    .uiFont(size: size * 0.45, weight: .semibold).foregroundStyle(Theme.textDim)
            }
        }
        .frame(width: size, height: size)
        .clipShape(Circle())
        .help(person?.login ?? "")
        .task(id: person?.avatarURL) {
            guard let url = person?.avatarURL else { return }
            // GitHub sizes avatars by `s=`; the small ones keep the cache light.
            let sized = url.contains("?") ? url + "&s=\(Int(size * 3))" : url + "?s=\(Int(size * 3))"
            if let cached = PRImageCache.shared.cached(sized) { image = cached; return }
            image = await PRImageCache.shared.load(sized)
        }
    }
}

/// A picture from a PR's description or a comment; a click zooms it.
struct PRRemoteImage: View {
    var url: String
    var alt: String
    @State private var image: NSImage?
    @State private var failed = false
    @State private var zoomed = false

    var body: some View {
        Group {
            if let image {
                Image(nsImage: image)
                    .resizable().scaledToFit()
                    .frame(maxWidth: min(image.size.width, 760), maxHeight: 460, alignment: .leading)
                    .clipShape(RoundedRectangle(cornerRadius: DS.Radius.md))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline))
                    .onTapGesture { zoomed = true }
                    .help("Click to zoom")
                    .accessibilityLabel(alt.isEmpty ? "Image" : alt)
            } else if failed {
                Label(alt.isEmpty ? "Image didn't load" : alt, systemImage: "photo.badge.exclamationmark")
                    .dsFont(.meta).foregroundStyle(Theme.textFaint)
            } else {
                RoundedRectangle(cornerRadius: DS.Radius.md).fill(Theme.card).frame(width: 220, height: 120)
                    .overlay(ProgressView().controlSize(.small))
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .task(id: url) {
            image = PRImageCache.shared.cached(url)
            guard image == nil else { return }
            image = await PRImageCache.shared.load(url)
            failed = image == nil
        }
        .sheet(isPresented: $zoomed) { if let image { PRZoomSheet(image: image, title: alt) } }
    }
}

/// A picture at full size, with zoom controls.
struct PRZoomSheet: View {
    var image: NSImage
    var title: String
    @Environment(\.dismiss) private var dismiss
    @State private var scale: CGFloat = 1

    var body: some View {
        VStack(spacing: 0) {
            WorkspaceHeader {
                Text(title.isEmpty ? "Image" : title)
                    .dsFont(.title)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
            } trailing: {
                HStack(spacing: 6) {
                    Button { scale = max(0.1, scale / 1.25) } label: { Image(systemName: "minus") }
                        .buttonStyle(ActionButtonStyle(tier: .icon))
                        .help("Zoom out")
                    Button { scale = 1 } label: {
                        Text("\(Int(scale * 100))%")
                            .dsFont(.mono)
                            .frame(minWidth: 40)
                    }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .help("Reset zoom")
                    Button { scale = min(8, scale * 1.25) } label: { Image(systemName: "plus") }
                        .buttonStyle(ActionButtonStyle(tier: .icon))
                        .help("Zoom in")
                    Button("Done") { dismiss() }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .keyboardShortcut(.cancelAction)
                }
            }
            ScrollView([.horizontal, .vertical]) {
                Image(nsImage: image)
                    .resizable()
                    .frame(width: image.size.width * scale, height: image.size.height * scale)
                    .padding(12)
            }
            .background(Theme.canvas)
        }
        .frame(minWidth: 640, idealWidth: 900, minHeight: 480, idealHeight: 680)
    }
}

/// A description or comment: markdown, with its pictures shown (and zoomable) between the paragraphs.
struct PRMarkdown: View {
    var markdown: String
    var html: String = ""

    var body: some View {
        let blocks = PRBody.blocks(markdown: markdown, html: html)
        VStack(alignment: .leading, spacing: 10) {
            ForEach(blocks) { block in
                switch block {
                case .text(_, let t): MarkdownMessageText(text: t).frame(maxWidth: .infinity, alignment: .leading)
                case .image(_, let url, let alt): PRRemoteImage(url: url, alt: alt)
                }
            }
        }
        .textSelection(.enabled)
    }
}

/// A tokenized compact pill (`DS.Radius.sm` 4pt, `DS.TypeRole.micro`): "Open", "Merged", a label.
struct PRPill: View {
    var text: String
    var symbol: String?
    var tint: Color
    var filled = true

    var body: some View {
        HStack(spacing: 3) {
            if let symbol { Image(systemName: symbol).dsFont(.micro, weight: .bold) }
            Text(text).dsFont(.micro)
        }
        .lineLimit(1)
        .fixedSize()
        .foregroundStyle(filled ? Theme.onColor(tint) : tint)
        .padding(.horizontal, 6).padding(.vertical, 2)
        .background(
            filled ? tint : tint.opacity(Theme.isDark ? 0.14 : 0.12),
            in: RoundedRectangle(cornerRadius: DS.Radius.sm)
        )
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.sm)
                .strokeBorder(filled ? .clear : tint.opacity(0.28), lineWidth: 0.5)
        )
    }
}

enum PRStyle {
    /// Maps a `PRSummary` onto the shared `PRState` enum so views reuse `PRStateIcon` and `Theme.prColor`.
    static func prState(_ pr: PRSummary) -> PRState {
        if pr.state == "MERGED" { return .merged }
        if pr.state == "CLOSED" { return .closed }
        return pr.isDraft ? .draft : .open
    }

    @MainActor static func stateColor(_ pr: PRSummary) -> Color {
        Theme.prColor(prState(pr))
    }

    static func stateText(_ pr: PRSummary) -> String {
        if pr.isDraft && pr.state == "OPEN" { return "Draft" }
        return pr.state.prefix(1) + pr.state.dropFirst().lowercased()
    }

    static func stateSymbol(_ pr: PRSummary) -> String {
        switch prState(pr) {
        case .merged: "arrow.triangle.merge"
        case .closed: "xmark.circle"
        case .draft: "circle.dashed"
        case .open, .unknown: "arrow.triangle.pull"
        }
    }

    @MainActor static func ciColor(_ state: String?) -> Color {
        switch state {
        case "SUCCESS": return Theme.green
        case "FAILURE", "ERROR": return Theme.red
        case "PENDING", "EXPECTED": return Theme.amber
        default: return Theme.textFaint
        }
    }

    @MainActor static func ciTextColor(_ state: String?) -> Color {
        switch state {
        case "SUCCESS": return Theme.green
        case "FAILURE", "ERROR": return Theme.redText
        case "PENDING", "EXPECTED": return Theme.amberText
        default: return Theme.textFaint
        }
    }

    @MainActor static func outcomeColor(_ o: PRCheck.Outcome) -> Color {
        switch o {
        case .passed: return Theme.green
        case .failed: return Theme.red
        case .pending: return Theme.amber
        case .skipped: return Theme.textFaint
        }
    }

    @MainActor static func outcomeTextColor(_ o: PRCheck.Outcome) -> Color {
        switch o {
        case .passed: return Theme.green
        case .failed: return Theme.redText
        case .pending: return Theme.amberText
        case .skipped: return Theme.textFaint
        }
    }

    static func outcomeSymbol(_ o: PRCheck.Outcome) -> String {
        switch o {
        case .passed: return "checkmark.circle.fill"
        case .failed: return "xmark.circle.fill"
        case .pending: return "clock.fill"
        case .skipped: return "minus.circle"
        }
    }

    static func reviewSymbol(_ state: String) -> (symbol: String, text: String) {
        switch state {
        case "APPROVED": return ("checkmark.circle.fill", "approved")
        case "CHANGES_REQUESTED": return ("exclamationmark.circle.fill", "requested changes")
        case "DISMISSED": return ("minus.circle", "review dismissed")
        default: return ("text.bubble.fill", "reviewed")
        }
    }

    @MainActor static func reviewColor(_ state: String) -> Color {
        switch state {
        case "APPROVED": return Theme.green
        case "CHANGES_REQUESTED": return Theme.redText
        default: return Theme.textDim
        }
    }

    static func ago(_ date: Date?) -> String {
        guard let date else { return "" }
        let f = RelativeDateTimeFormatter()
        f.unitsStyle = .abbreviated
        return f.localizedString(for: date, relativeTo: .now)
    }

    static func duration(_ t: TimeInterval?) -> String {
        guard let t else { return "" }
        let s = Int(t)
        return s >= 60 ? "\(s / 60)m \(s % 60)s" : "\(s)s"
    }

    @MainActor static func color(hex: String) -> Color {
        let v = UInt32(hex, radix: 16) ?? 0x888888
        var r = Double((v >> 16) & 0xff) / 255
        var g = Double((v >> 8) & 0xff) / 255
        var b = Double(v & 0xff) / 255
        // Lift dark GitHub label colors on dark surfaces so micro pill text stays legible (matching GitHub Dark).
        if Theme.isDark {
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b
            if luma < 0.42 {
                let lift = min(0.55, (0.48 - luma) * 1.15)
                r = r + (1 - r) * lift
                g = g + (1 - g) * lift
                b = b + (1 - b) * lift
            }
        }
        return Color(red: r, green: g, blue: b)
    }
}

/// ⌘-click anywhere in the review view puts what was clicked in the chat's composer.
@MainActor
enum PRMention {
    static var commandHeld: Bool { NSEvent.modifierFlags.contains(.command) }

    /// Puts `text` in the chat, showing the chat column when it is hidden. Returns true when ⌘ was held (the click
    /// was a mention and does nothing else).
    @discardableResult
    static func ifCommandHeld(_ text: @autoclosure () -> String, board: Board, store: AppStore) -> Bool {
        guard commandHeld else { return false }
        send(text(), board: board, store: store)
        return true
    }

    static func send(_ text: String, board: Board, store: AppStore) {
        if var b = store.board(board.id), b.review?.chatHidden == true {
            b.review?.chatHidden = nil
            store.updateBoard(b)
        }
        store.mateMentionRequest = MateMentionRequest(text: text)
    }
}
