import SwiftUI

/// The Shipping Yard's Board chat with the board's own canvas beside it, the way a mission shows its plan beside its
/// chat: the captain keeps one main canvas current (what's running, what waits on the user, where each mission stands),
/// and the user reads it while they talk. The canvas is on the left, the chat on a resizable rail on the right.
/// A board without one shows a button that asks the captain to draw it.
struct BoardChatWorkbench: View {
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    var mate: MateLink
    var openCanvas: () -> Void

    @State private var railWidth: CGFloat = 460
    @State private var liveRailWidth: CGFloat?
    @State private var dragStartRailWidth: CGFloat?

    private var chat: MateChat {
        MateChat.forAgent(mate.threadID, runtime: mate.effectiveRuntime, rex: mate.rex,
                          workspaceRoot: board.rex?.repoPath, rexRuntime: agents.rexRuntime)
    }

    private func clampRail(_ proposed: CGFloat, totalWidth: CGFloat) -> CGFloat {
        let maxRail = max(330, min(560, totalWidth * 0.48))
        return min(max(proposed, 330), maxRail)
    }

    var body: some View {
        GeometryReader { geo in
            let rail = clampRail(liveRailWidth ?? railWidth, totalWidth: geo.size.width)
            HStack(spacing: 0) {
                BoardCanvasPane(board: board, send: send)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                WorkbenchDivider(currentWidth: rail, totalWidth: geo.size.width,
                                 liveWidth: $liveRailWidth, dragStartWidth: $dragStartRailWidth) { railWidth = $0 }
                MissionChatArea(board: board, mate: mate, mission: nil, inFullView: true, openCanvas: openCanvas)
                    .frame(width: rail, height: geo.size.height)
                    .background(Theme.column)
            }
        }
    }

    private func send(_ text: String) {
        let chat = chat
        Task { _ = await chat.send(text, images: []) }
    }
}

/// The board's main canvas, under a one-line strip with when it was last drawn and a button asking the captain to bring
/// it up to date.
private struct BoardCanvasPane: View {
    @Environment(AppStore.self) private var store
    @Environment(\.uiTextScale) private var textScale
    var board: Board
    var send: (String) -> Void

    var body: some View {
        VStack(spacing: 0) {
            if let canvas = board.mainCanvas {
                strip(canvas)
                Rectangle().fill(Theme.hairline).frame(height: 1)
                MateCanvasSurface(board: board, preferredID: canvas.id)
                    .id(canvas.id)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                empty
            }
        }
        .background(Theme.canvas)
    }

    private func strip(_ canvas: MateCanvas) -> some View {
        HStack(spacing: 8) {
            // ⌘-click on the title mentions the canvas in the chat beside it.
            HStack(spacing: 8) {
                Image(systemName: "rectangle.on.rectangle.angled")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                Text(canvas.title)
                    .dsFont(.body, weight: .semibold)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                HStack(spacing: 3) {
                    Text("· v\(canvas.version) · updated")
                    Text(canvas.updatedAt, style: .relative)
                    Text("ago")
                }
                .dsFont(.mono)
                .foregroundStyle(Theme.textFaint)
                .lineLimit(1)
            }
            .contentShape(Rectangle())
            .onTapGesture {
                guard NSEvent.modifierFlags.contains(.command) else { return }
                Navigator.ask(quote: CanvasPicker.reference(canvas: canvas.title, version: canvas.version, id: canvas.id),
                              boardID: board.id, store: store)
            }
            .modifier(MateMentionHint(active: true, cornerRadius: DS.Radius.md))
            .help("⌘-click to mention this canvas in the chat")
            Spacer(minLength: 4)
            Button { send(Missions.boardCanvasRequest(board, refresh: true)) } label: {
                Label("Ask captain to refresh", systemImage: "arrow.triangle.2.circlepath")
            }
            .buttonStyle(ActionButtonStyle(tier: .secondary))
            .help("Ask the captain to bring this canvas up to date")
        }
        .padding(.horizontal, 12)
        .frame(minHeight: DS.BarHeight.telemetryStrip(scale: textScale))
        .background(Theme.column.opacity(0.65))
    }

    private var empty: some View {
        VStack(spacing: 10) {
            Image(systemName: "rectangle.on.rectangle.angled")
                .uiFont(size: 28)
                .foregroundStyle(Theme.textFaint)
            Text("No board canvas yet")
                .dsFont(.title)
                .foregroundStyle(Theme.text)
            Text("The captain keeps one page for the whole board here: what's running, what waits on you, where each mission stands.")
                .dsFont(.body)
                .foregroundStyle(Theme.textDim)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 360)
            Button { send(Missions.boardCanvasRequest(board, refresh: false)) } label: {
                Label("Make canvas", systemImage: "rectangle.badge.plus")
            }
            .buttonStyle(ActionButtonStyle(tier: .primary))
            .help("Ask the captain to draw the board's canvas")
        }
        .padding(30)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
