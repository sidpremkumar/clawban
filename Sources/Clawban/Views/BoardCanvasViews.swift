import SwiftUI

/// "Canvas" in the board's ⋯ menu: shows the captain's canvas, opens the linked ones in the browser, and links
/// or unlinks them.
struct BoardCanvasMenu: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var link: () -> Void

    var body: some View {
        let list = board.linkedCanvases
        let local = board.boardCanvases
        if list.isEmpty && local.isEmpty {
            Button(action: link) { Label("Link Canvas…", systemImage: "rectangle.on.rectangle") }
        } else {
            Menu {
                if !local.isEmpty {
                    Button("Show the Captain's Canvas") { withAnimation(Theme.springy) { store.openMatePanel(for: board.id, tab: .canvas) } }
                    Divider()
                }
                ForEach(list) { c in
                    Button { NSWorkspace.shared.open(c.url) } label: { Label(c.title, systemImage: "safari") }
                }
                if !list.isEmpty { Divider() }
                Button("Link Canvas…", action: link)
                if !list.isEmpty {
                    Menu("Copy Link") {
                        ForEach(list) { c in
                            Button(c.title) {
                                NSPasteboard.general.clearContents()
                                NSPasteboard.general.setString(c.url.absoluteString, forType: .string)
                            }
                        }
                    }
                    Menu("Unlink") {
                        ForEach(list) { c in Button(c.title) { store.unlinkCanvas(id: c.id, from: board.id) } }
                    }
                }
            } label: {
                Label("Canvas", systemImage: "rectangle.on.rectangle")
            }
        }
    }
}

/// The board's canvases in the next bar: one click opens each in the browser.
struct BoardCanvasChips: View {
    var board: Board
    var body: some View {
        ForEach(board.linkedCanvases) { c in
            Button { NSWorkspace.shared.open(c.url) } label: {
                HStack(spacing: 5) {
                    Image(systemName: "rectangle.on.rectangle.fill").foregroundStyle(Theme.textFaint)
                    Text(c.title).foregroundStyle(Theme.textDim).lineLimit(1)
                }
            }
            .buttonStyle(.plain)
            .help("Open this canvas in the browser: \(c.url.absoluteString)")
        }
    }
}

/// "Link Canvas…": paste a Studio canvas link or id.
struct LinkCanvasSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var boardID: UUID
    @State private var text = ""
    @State private var title = ""
    @FocusState private var focused: Field?

    private enum Field { case url, title }

    private var parsed: String? { LinkedCanvas.parseID(text) }
    private var board: Board? { store.board(boardID) }

    var body: some View {
        SheetChrome(
            title: "Link Canvas",
            systemImage: "rectangle.on.rectangle",
            subtitle: "Paste a Vitalize canvas to use as this board's status page. It shows in the bar "
                + "above the columns, and the board's agents can read and update it.",
            cancelTitle: "Close",
            cancelShortcut: .cancelAction,
            onCancel: { dismiss() },
            primaryTitle: "Link",
            primaryDisabled: parsed == nil,
            primaryShortcut: .defaultAction,
            onPrimary: save
        ) {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    TextField("https://studio.vitalize.build/c/…", text: $text)
                        .dsFont(.mono)
                        .focused($focused, equals: .url)
                        .panelField(focused: focused == .url)
                        .onSubmit(save)
                    TextField("Title (optional)", text: $title)
                        .dsFont(.body)
                        .focused($focused, equals: .title)
                        .panelField(focused: focused == .title)
                        .onSubmit(save)
                    if !text.trimmingCharacters(in: .whitespaces).isEmpty && parsed == nil {
                        Text("That isn't a Studio canvas link or id.")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.redText)
                    }
                    if let board, !board.linkedCanvases.isEmpty {
                        SettingsCard(title: "Linked") {
                            ForEach(board.linkedCanvases) { c in
                                HStack(spacing: 8) {
                                    Text(c.title).dsFont(.body).foregroundStyle(Theme.text)
                                    MonoBadge(text: c.id)
                                    Spacer()
                                    Button { store.unlinkCanvas(id: c.id, from: boardID) } label: {
                                        Image(systemName: "minus.circle")
                                    }
                                    .buttonStyle(ActionButtonStyle(tier: .icon))
                                    .help("Unlink")
                                }
                            }
                        }
                    }
                }
                .padding(16)
            }
        }
        .frame(width: 500, height: 340)
        .onAppear { focused = .url }
    }

    private func save() {
        guard let id = parsed else { return }
        store.linkCanvas(id: id, title: title, to: boardID)
        dismiss()
    }
}
