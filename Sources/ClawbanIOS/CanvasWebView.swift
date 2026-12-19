import SwiftUI
import WebKit

/// Renders the mate's HTML. `interactive: false` is a flat preview that ignores touches.
struct CanvasWebView: UIViewRepresentable {
    let html: String
    var interactive = true

    func makeUIView(context: Context) -> WKWebView {
        let web = WKWebView(frame: .zero)
        web.isOpaque = false
        web.backgroundColor = UIColor(red: 0.98, green: 0.976, blue: 0.96, alpha: 1)
        web.scrollView.backgroundColor = web.backgroundColor
        web.scrollView.isScrollEnabled = interactive
        web.isUserInteractionEnabled = interactive
        web.loadHTMLString(html, baseURL: nil)
        return web
    }

    func updateUIView(_ web: WKWebView, context: Context) {}
}

/// The canvas card on Home: a flat preview with an expand button.
struct CanvasCard: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        VStack(spacing: 0) {
            ZStack(alignment: .topTrailing) {
                CanvasWebView(html: MockData.canvasHTML, interactive: false)
                    .frame(height: 300)
                    .contentShape(Rectangle())
                    .onTapGesture { store.showCanvas = true }
                Button { store.showCanvas = true } label: {
                    Image(systemName: "arrow.up.left.and.arrow.down.right")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(.white)
                        .frame(width: 32, height: 32)
                        .background(.black.opacity(0.55), in: Circle())
                }
                .padding(10)
                .accessibilityLabel("Expand canvas")
            }
            CanvasTitleRow().padding(12)
        }
        .clipShape(RoundedRectangle(cornerRadius: Theme.cardRadius))
        .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius).stroke(Theme.border, lineWidth: 0.5))
        .background(Theme.card, in: RoundedRectangle(cornerRadius: Theme.cardRadius))
    }
}

struct CanvasTitleRow: View {
    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "doc.richtext").foregroundStyle(Theme.accentText)
            VStack(alignment: .leading, spacing: 2) {
                Text(MockData.canvasTitle).font(.system(size: 15, weight: .semibold)).foregroundStyle(Theme.text)
                Text(MockData.canvasSubtitle).font(.system(size: 12)).foregroundStyle(Theme.dim)
            }
            Spacer()
        }
    }
}

/// The right pane on a wide screen: the full, scrollable canvas.
struct CanvasPane: View {
    /// Keeps the title row clear of the Duo's status-bar column (see RootView).
    var trailingInset: CGFloat = 0

    var body: some View {
        VStack(spacing: 0) {
            CanvasTitleRow().padding(14).padding(.trailing, trailingInset)
            CanvasWebView(html: MockData.canvasHTML)
        }
        .background(Theme.card)
    }
}

struct CanvasFullScreen: View {
    @Environment(AppStore.self) private var store
    @State private var draft = ""

    var body: some View {
        ZStack(alignment: .bottom) {
            VStack(spacing: 0) {
                HStack(spacing: 12) {
                    Button { store.showCanvas = false } label: {
                        Image(systemName: "xmark").font(.system(size: 15, weight: .semibold))
                            .frame(width: 36, height: 36)
                    }
                    .accessibilityLabel("Close")
                    Text(MockData.canvasTitle).font(.system(size: 16, weight: .semibold)).lineLimit(1)
                    Spacer()
                    ShareLink(item: MockData.canvasTitle) {
                        Image(systemName: "square.and.arrow.up").font(.system(size: 15, weight: .semibold))
                            .frame(width: 36, height: 36)
                    }
                }
                .foregroundStyle(Theme.text)
                .padding(.horizontal, 12).padding(.vertical, 6)
                .background(Theme.bar)
                CanvasWebView(html: MockData.canvasHTML)
            }
            ComposerBar(placeholder: MockData.followUp, text: $draft) { text in
                store.send(text)
                draft = ""
            }
            .padding(12)
        }
        .background(Theme.background)
    }
}
