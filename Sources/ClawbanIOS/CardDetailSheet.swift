import SwiftUI

struct CardDetailSheet: View {
    @Environment(AppStore.self) private var store
    let item: WorkItem
    @State private var choice = 0
    @State private var draft = ""

    private let options = ["Block the merge until it's reviewed", "Only warn, and let me merge anyway"]

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text("\(item.id) · \(store.board.name)").font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(Theme.dim)
                Text(item.title).font(.system(size: 22, weight: .bold)).foregroundStyle(Theme.text)
                HStack(spacing: 8) {
                    TintChip(text: item.state == .waiting ? "Needs you" : "Working", tint: item.state == .waiting ? Theme.needsYou : Theme.working)
                    TintChip(text: "High", systemImage: "flag.fill", tint: Theme.red)
                    TintChip(text: item.runtime, systemImage: "terminal", tint: Theme.accent, textColor: Theme.accentText)
                }
                asks
                pullRequest
                latestMessage
                ComposerBar(placeholder: "Reply to the agent", text: $draft) { _ in draft = "" }
            }
            .padding(18)
        }
        .background(Theme.sheet)
        .presentationDetents([.large])
    }

    private var asks: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("The agent asks".uppercased()).font(.system(size: 11, weight: .bold)).tracking(0.7)
                .foregroundStyle(Theme.needsYou)
            Text(item.summary).font(.system(size: 15, weight: .medium)).foregroundStyle(Theme.text)
            ForEach(options.indices, id: \.self) { i in
                Button { choice = i } label: {
                    HStack(spacing: 10) {
                        Image(systemName: choice == i ? "largecircle.fill.circle" : "circle")
                            .foregroundStyle(choice == i ? Theme.needsYou : Theme.label)
                        Text(options[i]).font(.system(size: 14)).foregroundStyle(Theme.text)
                        Spacer()
                    }
                    .padding(11)
                    .cardSurface(choice == i ? Theme.cardSelected : Theme.card, radius: 11)
                }
            }
            Button { store.answer(item) } label: {
                Text("Send answer").font(.system(size: 15, weight: .bold)).foregroundStyle(.black)
                    .frame(maxWidth: .infinity).padding(.vertical, 12)
                    .background(Theme.needsYou, in: RoundedRectangle(cornerRadius: 11))
            }
        }
        .padding(14)
        .background(Theme.needsYou.opacity(0.10), in: RoundedRectangle(cornerRadius: Theme.cardRadius))
        .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius).stroke(Theme.needsYou.opacity(0.35), lineWidth: 0.5))
    }

    private var pullRequest: some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionLabel("Pull request")
            HStack(spacing: 10) {
                Image(systemName: "arrow.triangle.pull").foregroundStyle(Theme.green)
                Text("#170").font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
                TintChip(text: "Checks pass", systemImage: "checkmark", tint: Theme.green)
                Spacer()
            }
            Text("+214 −38 · 6 files").font(.system(size: 13, design: .monospaced)).foregroundStyle(Theme.dim)
        }
        .padding(14).frame(maxWidth: .infinity, alignment: .leading).cardSurface()
    }

    private var latestMessage: some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionLabel("Latest from the agent")
            Text("I added the review step after the PR opens. Before I wire the merge gate I need to know which behaviour you want.")
                .font(.system(size: 14)).foregroundStyle(Theme.text)
        }
        .padding(14).frame(maxWidth: .infinity, alignment: .leading).cardSurface()
    }
}
