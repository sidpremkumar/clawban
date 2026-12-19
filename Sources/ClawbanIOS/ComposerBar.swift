import SwiftUI

/// Chat composer: "Ask the captain… @ a card", mic and send.
struct ComposerBar: View {
    let placeholder: String
    @Binding var text: String
    let onSend: (String) -> Void

    var body: some View {
        HStack(spacing: 10) {
            TextField("", text: $text, prompt: Text(placeholder).foregroundStyle(Theme.label))
                .font(.system(size: 15))
                .foregroundStyle(Theme.text)
                .submitLabel(.send)
                .onSubmit { onSend(text) }
            Image(systemName: "mic").foregroundStyle(Theme.dim)
            Button { onSend(text) } label: {
                Image(systemName: "arrow.up")
                    .font(.system(size: 14, weight: .bold))
                    .foregroundStyle(.white)
                    .frame(width: 30, height: 30)
                    .background(Theme.accent, in: Circle())
            }
            .accessibilityLabel("Send")
        }
        .padding(.leading, 14).padding(.trailing, 7).padding(.vertical, 7)
        .background(Theme.cardSelected, in: Capsule())
        .overlay(Capsule().stroke(Theme.border, lineWidth: 0.5))
        .shadow(color: .black.opacity(0.4), radius: 10, y: 4)
    }
}
