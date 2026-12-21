import AppKit
import SwiftUI

/// Visual tone for an app-wide floating toast notification.
enum ToastTone: Equatable, Sendable {
    case info
    case success
    case warning
    case error

    var symbol: String {
        switch self {
        case .info: "info.circle.fill"
        case .success: "checkmark.circle.fill"
        case .warning: "exclamationmark.triangle.fill"
        case .error: "xmark.octagon.fill"
        }
    }

    @MainActor var tint: Color {
        switch self {
        case .info: Theme.blue
        case .success: Theme.green
        case .warning: Theme.amber
        case .error: Theme.red
        }
    }

    @MainActor var textTint: Color {
        switch self {
        case .info: Theme.blue
        case .success: Theme.green
        case .warning: Theme.amberText
        case .error: Theme.redText
        }
    }
}

/// Primary or secondary action button shown inside a toast.
struct ToastAction: Identifiable {
    let id: UUID
    var title: String
    var systemImage: String?
    var tier: DS.ButtonTier
    var tint: Color?
    /// Runs when clicked. Return `true` to dismiss the toast once complete, or `false` to keep it open.
    var handler: @MainActor () async -> Bool

    init(
        id: UUID = UUID(),
        title: String,
        systemImage: String? = nil,
        tier: DS.ButtonTier = .secondary,
        tint: Color? = nil,
        handler: @escaping @MainActor () async -> Bool
    ) {
        self.id = id
        self.title = title
        self.systemImage = systemImage
        self.tier = tier
        self.tint = tint
        self.handler = handler
    }
}

/// Compact icon-only utility button shown on the trailing side of a toast's action row (e.g. Open in T3, Copy error).
struct ToastIconAction: Identifiable {
    let id: UUID
    var systemImage: String
    var help: String
    var handler: @MainActor () -> Void

    init(id: UUID = UUID(), systemImage: String, help: String, handler: @escaping @MainActor () -> Void) {
        self.id = id
        self.systemImage = systemImage
        self.help = help
        self.handler = handler
    }
}

/// One floating toast card managed by `ToastCenter`.
struct ToastItem: Identifiable {
    let id: UUID
    /// Deduplication key (e.g. `"chat-error:<threadID>"`) so repeated errors update in place instead of stacking.
    var dedupKey: String?
    var tone: ToastTone
    var title: String
    var detail: String?
    /// Unabbreviated error text surfaced in tooltips and the copy utility button when different from `detail`.
    var rawDetail: String?
    var actions: [ToastAction]
    var iconActions: [ToastIconAction]
    /// Auto-dismiss delay. `nil` stays visible until the user dismisses it, triggers recovery, or the condition clears.
    var duration: Duration?

    init(
        id: UUID = UUID(),
        dedupKey: String? = nil,
        tone: ToastTone,
        title: String,
        detail: String? = nil,
        rawDetail: String? = nil,
        actions: [ToastAction] = [],
        iconActions: [ToastIconAction] = [],
        duration: Duration? = .seconds(5)
    ) {
        self.id = id
        self.dedupKey = dedupKey
        self.tone = tone
        self.title = title
        self.detail = detail
        self.rawDetail = rawDetail
        self.actions = actions
        self.iconActions = iconActions
        self.duration = duration
    }
}

/// Queue of floating toasts rendered by `ToastOverlay` at the window's top-trailing corner.
@MainActor
@Observable
final class ToastCenter {
    static let maxVisible = 3

    private(set) var items: [ToastItem] = []
    /// Tracks which toast currently has an in-flight async action (by toast ID -> action ID).
    private(set) var runningActions: [UUID: UUID] = [:]
    @ObservationIgnored private var dismissTasks: [UUID: Task<Void, Never>] = [:]
    @ObservationIgnored private var hoveredIDs: Set<UUID> = []

    /// Adds or replaces a toast (matching `dedupKey` updates in place). Returns its active ID.
    @discardableResult
    func show(_ item: ToastItem) -> UUID {
        if let key = item.dedupKey, let existingIndex = items.firstIndex(where: { $0.dedupKey == key }) {
            let existingID = items[existingIndex].id
            cancelTimer(for: existingID)
            var replacement = item
            // Keep a fresh view identity only when switching away from an existing non-running item?
            // Preserving `existingID` prevents jarring pop-out/pop-in when updating in place.
            replacement = ToastItem(
                id: existingID,
                dedupKey: item.dedupKey,
                tone: item.tone,
                title: item.title,
                detail: item.detail,
                rawDetail: item.rawDetail,
                actions: item.actions,
                iconActions: item.iconActions,
                duration: item.duration
            )
            items[existingIndex] = replacement
            scheduleAutoDismissIfNeeded(for: replacement)
            return existingID
        }

        items.append(item)
        trimToLimit()
        scheduleAutoDismissIfNeeded(for: item)
        return item.id
    }

    func dismiss(id: UUID) {
        cancelTimer(for: id)
        hoveredIDs.remove(id)
        runningActions.removeValue(forKey: id)
        items.removeAll { $0.id == id }
    }

    func dismiss(dedupKey: String) {
        let matching = items.filter { $0.dedupKey == dedupKey }.map(\.id)
        for id in matching {
            dismiss(id: id)
        }
    }

    func dismissAll() {
        for task in dismissTasks.values { task.cancel() }
        dismissTasks.removeAll()
        hoveredIDs.removeAll()
        runningActions.removeAll()
        items.removeAll()
    }

    /// Pauses auto-dismiss while the user hovers over a toast and resumes it when the pointer leaves.
    func setHovering(_ hovering: Bool, id: UUID) {
        if hovering {
            hoveredIDs.insert(id)
            cancelTimer(for: id)
        } else {
            hoveredIDs.remove(id)
            if let item = items.first(where: { $0.id == id }), runningActions[id] == nil {
                scheduleAutoDismissIfNeeded(for: item)
            }
        }
    }

    /// Runs an action button inside `toastID`, guarding against duplicate clicks and dismissing if the handler returns `true`.
    func runAction(_ action: ToastAction, for toastID: UUID) async {
        guard runningActions[toastID] == nil else { return }
        runningActions[toastID] = action.id
        cancelTimer(for: toastID)
        let shouldDismiss = await action.handler()
        runningActions.removeValue(forKey: toastID)
        if shouldDismiss {
            dismiss(id: toastID)
        } else if let item = items.first(where: { $0.id == toastID }), !hoveredIDs.contains(toastID) {
            scheduleAutoDismissIfNeeded(for: item)
        }
    }

    private func trimToLimit() {
        while items.count > Self.maxVisible {
            if let evictIndex = items.firstIndex(where: { runningActions[$0.id] == nil }) {
                let evicted = items.remove(at: evictIndex)
                cancelTimer(for: evicted.id)
                hoveredIDs.remove(evicted.id)
            } else {
                break
            }
        }
    }

    private func scheduleAutoDismissIfNeeded(for item: ToastItem) {
        cancelTimer(for: item.id)
        guard let duration = item.duration, !hoveredIDs.contains(item.id), runningActions[item.id] == nil else { return }
        let id = item.id
        dismissTasks[id] = Task { @MainActor [weak self] in
            try? await Task.sleep(for: duration)
            guard !Task.isCancelled else { return }
            self?.dismiss(id: id)
        }
    }

    private func cancelTimer(for id: UUID) {
        dismissTasks.removeValue(forKey: id)?.cancel()
    }
}

/// Top-trailing floating stack of toasts overlaid over the main window without blocking composers or headers.
struct ToastOverlay: View {
    var center: ToastCenter
    @Environment(\.uiTextScale) private var textScale
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        if !center.items.isEmpty {
            VStack(alignment: .trailing, spacing: 8) {
                ForEach(center.items) { item in
                    ToastCard(item: item, center: center)
                        .transition(reduceMotion ? .opacity : .move(edge: .top).combined(with: .opacity))
                }
            }
            .padding(.top, DS.BarHeight.workspaceHeader(scale: textScale) + 10)
            .padding(.trailing, 14)
            .animation(reduceMotion ? .easeInOut(duration: 0.15) : Theme.springy, value: center.items.map(\.id))
        }
    }
}

private struct ToastCard: View {
    var item: ToastItem
    var center: ToastCenter
    @State private var copiedError = false

    private var activeActionID: UUID? { center.runningActions[item.id] }
    private var isBusy: Bool { activeActionID != nil }
    private var copyableError: String? {
        let raw = (item.rawDetail ?? item.detail)?.trimmingCharacters(in: .whitespacesAndNewlines)
        guard item.tone == .warning || item.tone == .error, let raw, !raw.isEmpty else { return nil }
        return raw
    }

    var body: some View {
        let borderTint: Color = (item.tone == .warning || item.tone == .error)
            ? item.tone.tint.opacity(0.35)
            : Theme.hairlineStrong
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top, spacing: 8) {
                Image(systemName: item.tone.symbol)
                    .dsFont(.body, weight: .semibold)
                    .foregroundStyle(item.tone.textTint)
                    .padding(.top, 1)
                VStack(alignment: .leading, spacing: 3) {
                    Text(item.title)
                        .dsFont(.body, weight: .semibold)
                        .foregroundStyle(Theme.text)
                        .fixedSize(horizontal: false, vertical: true)
                    if let detail = item.detail, !detail.isEmpty {
                        Text(detail)
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                            .lineLimit(3)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                Button {
                    center.dismiss(id: item.id)
                } label: {
                    Image(systemName: "xmark")
                        .dsFont(.micro, weight: .bold)
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .disabled(isBusy)
                .help("Dismiss")
                .accessibilityLabel("Dismiss notification")
            }

            if !item.actions.isEmpty || !item.iconActions.isEmpty || copyableError != nil {
                HStack(spacing: 6) {
                    ForEach(item.actions) { action in
                        let runningThis = activeActionID == action.id
                        Button {
                            Task { await center.runAction(action, for: item.id) }
                        } label: {
                            HStack(spacing: 5) {
                                if runningThis {
                                    Spinner(color: action.tier == .primary ? Theme.onColor(action.tint ?? Theme.accent) : Theme.textDim, size: 10)
                                } else if let symbol = action.systemImage {
                                    Image(systemName: symbol).dsFont(.micro)
                                }
                                Text(action.title)
                            }
                        }
                        .buttonStyle(ActionButtonStyle(tier: action.tier, tint: action.tint))
                        .disabled(isBusy)
                    }
                    Spacer(minLength: 4)
                    ForEach(item.iconActions) { iconAction in
                        Button(action: iconAction.handler) {
                            Image(systemName: iconAction.systemImage)
                                .dsFont(.meta, weight: .medium)
                        }
                        .buttonStyle(ActionButtonStyle(tier: .icon))
                        .disabled(isBusy)
                        .help(iconAction.help)
                        .accessibilityLabel(iconAction.help)
                    }
                    if let copyableError {
                        Button {
                            NSPasteboard.general.clearContents()
                            NSPasteboard.general.setString(copyableError, forType: .string)
                            copiedError = true
                            Task { @MainActor in
                                try? await Task.sleep(for: .seconds(1.5))
                                copiedError = false
                            }
                        } label: {
                            Image(systemName: copiedError ? "checkmark" : "doc.on.doc")
                                .dsFont(.micro, weight: .medium)
                        }
                        .buttonStyle(ActionButtonStyle(tier: .icon, tint: copiedError ? Theme.green : nil))
                        .help(copiedError ? "Copied error details" : "Copy full error")
                        .accessibilityLabel("Copy full error")
                    }
                }
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .frame(minWidth: 300, maxWidth: 400, alignment: .leading)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.lg)
                .strokeBorder(borderTint, lineWidth: 1)
        )
        .shadow(color: .black.opacity(Theme.shadowOpacity(0.28)), radius: 14, y: 6)
        .help(item.rawDetail ?? item.detail ?? "")
        .onHover { center.setHovering($0, id: item.id) }
    }
}
