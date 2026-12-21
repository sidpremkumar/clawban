import AppKit
import SwiftUI

/// One transcript item. Equatable so SwiftUI skips rows whose item didn't change between polls.
struct TranscriptRow: View, Equatable {
    var item: TranscriptItem
    var onOpenImage: (TranscriptImage) -> Void

    static func == (a: TranscriptRow, b: TranscriptRow) -> Bool { a.item == b.item }

    var body: some View {
        switch item.kind {
        case .message(let isUser, let text, let images, let fromAgent):
            if isUser, images.isEmpty, let note = ChatNote.classify(text, fromAgent: fromAgent) {
                ChatNoteRow(note: note)
            } else {
                // What's left from Clawban is the user's own message, typed in the panel's composer.
                MessageBubble(text: text, isUser: isUser, images: images,
                              streaming: item.streaming || item.status == .running, onOpenImage: onOpenImage)
            }
        case .reasoning(let text):
            ReasoningRow(text: text, live: item.streaming || item.status.isLive)
        case .tool(let tool):
            ToolRow(tool: tool, status: item.status)
        case .request(let text, let pending):
            RequestRow(text: text, waiting: item.status == .waiting, pending: pending)
        case .notice(let text, let isError):
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Image(systemName: isError ? "exclamationmark.triangle.fill" : "info.circle")
                    .foregroundStyle(isError ? Theme.redText : Theme.textFaint)
                Text(text).foregroundStyle(isError ? Theme.redText : Theme.textDim).textSelection(.enabled)
            }
            .dsFont(.meta)
            .padding(.leading, 4)
        }
    }
}

/// A message. The user's is a bubble on the right; the agent's is plain text across the chat, since it is what the
/// chat is mostly made of and what the user reads.
struct MessageBubble: View {
    var text: String
    var isUser: Bool
    var images: [TranscriptImage] = []
    var streaming = false
    var onOpenImage: (TranscriptImage) -> Void = { _ in }
    @Environment(\.chatLinkIndex) private var linkIndex
    @State private var showsAll = false

    /// The start of a long message the user "sent" (an agent's brief, a pasted log), or nil when it is short enough.
    static func excerpt(_ text: String, lines: Int = 12, characters: Int = 900) -> String? {
        let all = text.split(separator: "\n", omittingEmptySubsequences: false)
        guard all.count > lines + 4 || text.count > characters + 300 else { return nil }
        var head = String(all.prefix(lines).joined(separator: "\n").prefix(characters))
        // Cut inside a fenced block: close it.
        if head.components(separatedBy: "```").count % 2 == 0 { head += "\n```" }
        return head.trimmingCharacters(in: .whitespacesAndNewlines) + " …"
    }

    var body: some View {
        if isUser {
            let excerpt = Self.excerpt(text)
            HStack {
                Spacer(minLength: 40)
                VStack(alignment: .trailing, spacing: 6) {
                    strip
                    if !text.isEmpty || streaming {
                        VStack(alignment: .leading, spacing: 8) {
                            message(showsAll ? text : excerpt ?? text)
                            if excerpt != nil {
                                Button(showsAll ? "Show less" : "Show all") { showsAll.toggle() }
                                    .buttonStyle(.plain).dsFont(.meta, weight: .semibold).foregroundStyle(Theme.accent)
                            }
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .background(Theme.accent.opacity(Theme.isDark ? 0.16 : 0.12),
                                    in: RoundedRectangle(cornerRadius: DS.Radius.lg))
                        .overlay(
                            RoundedRectangle(cornerRadius: DS.Radius.lg)
                                .strokeBorder(Theme.accent.opacity(0.28), lineWidth: 1)
                        )
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .trailing)
        } else {
            let parts = ChatFooterLink.split(text, boardID: linkIndex?.boardID)
            VStack(alignment: .leading, spacing: 8) {
                strip
                if !text.isEmpty || streaming { message(parts.body) }
                if let link = parts.link {
                    Button(link.label) { _ = ChatLinks.open(link.url) }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    @ViewBuilder private var strip: some View {
        if !images.isEmpty { ImageStrip(images: images, alignTrailing: isUser, onOpen: onOpenImage) }
    }

    private func message(_ body: String) -> some View {
        HStack(alignment: .lastTextBaseline, spacing: 4) {
            MarkdownMessageText(text: body)
                .tint(Theme.accent)
                .environment(\.openURL, OpenURLAction { ChatLinks.open($0) })
            if streaming { PulseDot(color: Theme.accent, size: 5) }
        }
    }
}

/// A folding line in the transcript: every kind of work looks the same, quiet, with no box.
private struct FoldLine<Content: View>: View {
    var expanded: Bool
    var canExpand = true
    var toggle: () -> Void
    @ViewBuilder var content: Content
    @State private var hovering = false

    var body: some View {
        Button { if canExpand { withAnimation(Theme.snappy) { toggle() } } } label: {
            HStack(spacing: 6) {
                content
                if canExpand {
                    Image(systemName: "chevron.right").dsFont(.micro)
                        .rotationEffect(.degrees(expanded ? 90 : 0))
                        .opacity(hovering || expanded ? 1 : 0.5)
                }
                Spacer(minLength: 0)
            }
            .dsFont(.meta)
            .foregroundStyle(hovering && canExpand ? Theme.text : Theme.textDim)
            .padding(.vertical, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}

/// What an unfolded line shows: indented along a thin rail.
private struct FoldRail: ViewModifier {
    func body(content: Content) -> some View {
        content
            .padding(.leading, 14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .overlay(alignment: .leading) {
                Rectangle().fill(Theme.hairlineStrong).frame(width: 1).padding(.leading, 5)
            }
    }
}

/// The work between two messages, folded into one line; unfolds into its steps.
struct ActivityRow: View, Equatable {
    var items: [TranscriptItem]
    @State private var expanded = false

    static func == (a: ActivityRow, b: ActivityRow) -> Bool { a.items == b.items }

    var body: some View {
        // One step is its own line: folding it again would only add a click.
        if items.count == 1, let only = items.first {
            TranscriptRow(item: only, onOpenImage: { _ in }).equatable()
        } else {
            folded
        }
    }

    private var folded: some View {
        let summary = ActivitySummary(items)
        return VStack(alignment: .leading, spacing: 6) {
            FoldLine(expanded: expanded, toggle: { expanded.toggle() }) {
                if summary.live { Spinner(color: Theme.blue, size: 9) }
                if summary.fromClawban { Image(systemName: ChatNote.Kind.clawban.symbol).dsFont(.micro) }
                Text(InlineMarkdown.plain(summary.text)).lineLimit(1).truncationMode(.tail)
                if let detail = summary.detail {
                    Text("· " + detail).dsFont(.mono).foregroundStyle(Theme.textFaint).fixedSize()
                }
                if summary.failed > 0 {
                    Text("· \(summary.failed) failed").dsFont(.mono).foregroundStyle(Theme.redText).fixedSize()
                }
            }
            .help(expanded ? "Hide the steps" : "Show the steps")
            if expanded {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(items) { TranscriptRow(item: $0, onOpenImage: { _ in }).equatable() }
                }
                .modifier(FoldRail())
            }
        }
    }
}

/// A note between the board's threads or from Clawban (`ChatNote`): one slim line, expanded on click.
struct ChatNoteRow: View {
    var note: ChatNote.Note
    @State private var expanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            FoldLine(expanded: expanded, toggle: { expanded.toggle() }) {
                Image(systemName: note.kind.symbol).dsFont(.micro).frame(width: 14)
                Text(note.kind.label).fontWeight(.semibold).fixedSize()
                if !expanded {
                    Text(note.summary).lineLimit(1).truncationMode(.tail).foregroundStyle(Theme.textFaint)
                }
            }
            .help(expanded ? "Collapse" : "Show the whole message")
            if expanded {
                MarkdownMessageText(text: note.body)
                    .tint(Theme.accent)
                    .environment(\.openURL, OpenURLAction { ChatLinks.open($0) })
                    .opacity(0.85)
                    .modifier(FoldRail())
            }
        }
    }
}

/// Links in chat messages: T3 thread links open in the T3 Code app (not the browser); the rest go to the system.
enum ChatLinks {
    static func isT3(_ url: URL) -> Bool {
        guard let host = url.host?.lowercased(), url.scheme == "https" || url.scheme == "http" else { return false }
        return host == "t3.codes" || host.hasSuffix(".t3.codes")
    }

    @MainActor
    static func open(_ url: URL) -> OpenURLAction.Result {
        // ⌘-click on a card, issue or PR link adds its card to the chat; a plain click opens what it names.
        if Navigator.mentionIfCommandHeld(url) { return .handled }
        if DeepLink(url: url) != nil { return Navigator.handle(url) ? .handled : .discarded }
        return openExternal(url) ? .handled : .systemAction
    }

    /// GitHub PR and Linear links follow the user's opener settings (e.g. Linear app / Donzo); T3 links open the T3
    /// app. Returns false for anything else, which the caller hands to the system.
    @MainActor @discardableResult
    static func openExternal(_ url: URL) -> Bool {
        if PROpener.parse(url.absoluteString) != nil {
            PROpener.open(url.absoluteString)
            return true
        }
        if LinearOpener.appURL(for: url.absoluteString) != nil {
            LinearOpener.open(url: url.absoluteString)
            return true
        }
        guard isT3(url) else { return false }
        T3Client.open(link: url.absoluteString)
        return true
    }
}

struct ImageStrip: View {
    var images: [TranscriptImage]
    var alignTrailing: Bool
    var onOpen: (TranscriptImage) -> Void

    var body: some View {
        VStack(alignment: alignTrailing ? .trailing : .leading, spacing: 3) {
            HStack(spacing: 6) {
                ForEach(images) { img in
                    Button { onOpen(img) } label: {
                        Group {
                            if let ns = Thumbnails.image(for: img.url) {
                                Image(nsImage: ns).resizable().scaledToFit()
                            } else {
                                VStack(spacing: 3) {
                                    Image(systemName: "photo")
                                    Text(img.name).lineLimit(1).dsFont(.micro)
                                }
                                .foregroundStyle(Theme.textFaint)
                                .frame(width: 90, height: 70)
                            }
                        }
                        .frame(maxWidth: 160, maxHeight: 120)
                        .clipShape(RoundedRectangle(cornerRadius: DS.Radius.lg))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                    .help(img.name)
                }
            }
            if images.contains(where: \.sentAsPath) {
                Text("sent as file path").dsFont(.micro).foregroundStyle(Theme.textFaint)
                    .help("T3's CLI can't attach images, so Clawban saved the image and put its path in the message for the agent to open.")
            }
        }
    }
}

struct ReasoningRow: View {
    var text: String
    var live: Bool
    @State private var expanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            FoldLine(expanded: expanded, canExpand: !text.isEmpty, toggle: { expanded.toggle() }) {
                Image(systemName: "brain").dsFont(.micro).frame(width: 14)
                Text(live ? "Thinking…" : "Thought")
                if live { Spinner(color: Theme.blue, size: 8) }
            }
            if expanded && !text.isEmpty {
                Text(text)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                    .textSelection(.enabled)
                    .modifier(FoldRail())
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct ToolRow: View {
    var tool: TranscriptTool
    var status: TranscriptItemStatus
    @State private var expanded = false

    private var icon: String {
        switch tool.kind {
        case .command: "terminal"
        case .edit: "pencil.line"
        case .mcp: "wrench.and.screwdriver"
        case .search: "magnifyingglass"
        case .web: "globe"
        case .subagent: "person.2"
        case .other: "gearshape"
        }
    }

    private var summary: AttributedString {
        (try? AttributedString(markdown: tool.summary)) ?? AttributedString(tool.summary)
    }

    private var hasDetail: Bool { tool.output != nil || (tool.input.map { $0 != tool.summary } ?? false) }

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            FoldLine(expanded: expanded, canExpand: hasDetail, toggle: { expanded.toggle() }) {
                Image(systemName: icon).dsFont(.micro).frame(width: 14)
                Text(summary).lineLimit(1).truncationMode(.middle)
                statusMark
            }
            if expanded {
                VStack(alignment: .leading, spacing: 6) {
                    if let input = tool.input, !input.isEmpty, tool.kind != .edit || tool.output == nil {
                        detail(input, dim: false)
                    }
                    if let output = tool.output { detail(output, dim: true) }
                }
                .modifier(FoldRail())
            }
        }
    }

    @ViewBuilder private var statusMark: some View {
        switch status {
        case .running, .pending: Spinner(color: Theme.blue, size: 9)
        case .waiting: PulseDot(color: Theme.amber, size: 6)
        case .failed: Image(systemName: "xmark.circle.fill").foregroundStyle(Theme.redText).dsFont(.micro)
        case .interrupted, .cancelled: Image(systemName: "stop.circle").foregroundStyle(Theme.textFaint).dsFont(.micro)
        default: EmptyView()   // done is the normal case; only what isn't gets a mark
        }
    }

    private func detail(_ s: String, dim: Bool) -> some View {
        ScrollView([.vertical, .horizontal]) {
            Text(s)
                .dsFont(.mono)
                .foregroundStyle(dim ? Theme.textDim : Theme.text)
                .textSelection(.enabled)
                .fixedSize()
                .padding(8)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .defaultScrollAnchor(.topLeading, for: .alignment)
        .frame(maxHeight: 220)
        .fixedSize(horizontal: false, vertical: true)
        .background(Theme.codeBackground, in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
    }
}

struct RequestRow: View {
    var text: String
    var waiting: Bool
    /// The request's form, docked at the bottom of the chat while it waits; nil (or `.inT3`) when only T3 can answer.
    var pending: T3PendingRequest?

    private var kind: T3RequestKind { pending?.kind ?? .question }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Label(waiting ? Self.waitingLabel(kind) : Self.doneLabel(kind, text: text), systemImage: kind.symbol)
                .dsFont(.meta, weight: .semibold)
                .foregroundStyle(waiting ? Theme.amberText : Theme.textDim)
            if waiting, let pending, pending.canAnswerHere {
                // The form below shows the details; don't repeat them here.
                Label(Self.answerBelow(pending), systemImage: "arrow.down")
                    .dsFont(.body).foregroundStyle(Theme.text)
            } else {
                Text(text).dsFont(.body).foregroundStyle(Theme.text).textSelection(.enabled)
                if waiting {
                    Text("This one can only be answered in T3.").dsFont(.meta).foregroundStyle(Theme.textDim)
                }
            }
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Theme.amber.opacity(waiting ? 0.10 : 0.04), in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.amber.opacity(waiting ? 0.40 : 0.18), lineWidth: 1))
    }

    static func waitingLabel(_ kind: T3RequestKind) -> String {
        switch kind {
        case .approval: return "Waiting for your approval"
        case .question: return "Waiting for your answer"
        case .secret: return "Waiting for a secret"
        case .link: return "Waiting for a linked environment"
        }
    }

    static func doneLabel(_ kind: T3RequestKind, text: String = "") -> String {
        switch kind {
        case .approval: return "Asked for approval"
        case .question:
            let answered = text.split(separator: "\n").contains { $0.hasPrefix("✓ ") || $0.hasPrefix("✎ ") }
            return answered ? "Asked · answered" : "Asked"
        case .secret: return "Asked for a secret"
        case .link: return "Asked to link"
        }
    }

    static func answerBelow(_ r: T3PendingRequest) -> String {
        switch r.form {
        case .question(let q):
            return q.questions.count == 1 ? "Answer the question below" : "Answer the \(q.questions.count) questions below"
        case .approval: return "Approve or decline below"
        case .secret: return "Enter it below"
        case .inT3: return ""
        }
    }
}

/// A larger view of an image, opened by clicking a thumbnail.
struct ImagePreviewSheet: View {
    var url: URL
    var name: String
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        SheetChrome(
            title: name,
            systemImage: "photo",
            cancelTitle: nil,
            primaryTitle: "Done",
            onPrimary: { dismiss() }
        ) {
            Group {
                if let img = NSImage(contentsOf: url) {
                    Image(nsImage: img).resizable().scaledToFit()
                        .padding(14)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    Text("The image file is missing:\n\(url.path)")
                        .dsFont(.body).foregroundStyle(Theme.textDim)
                        .multilineTextAlignment(.center)
                        .padding(16)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
        } footerLeading: {
            Button("Open in Preview") { NSWorkspace.shared.open(url) }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
            Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([url]) }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
        }
        .frame(minWidth: 520, idealWidth: 820, minHeight: 380, idealHeight: 620)
    }
}

struct PreviewTarget: Identifiable {
    var url: URL
    var name: String
    var id: String { url.path }
}
