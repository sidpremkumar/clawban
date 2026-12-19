import SwiftUI

/// Clawban Classic, dark and lifted. The iPhone app is self-contained: nothing here is shared with the Mac target.
enum Theme {
    static let background = Color(hex: 0x0E0E11)
    static let card = Color(hex: 0x1A1A1F)
    static let cardSelected = Color(hex: 0x212127)
    static let sheet = Color(hex: 0x141418)
    static let bar = Color(hex: 0x121215)
    static let border = Color.white.opacity(0.10)
    static let text = Color.white.opacity(0.92)
    static let dim = Color.white.opacity(0.60)
    static let label = Color.white.opacity(0.50)

    static let accent = Color(hex: 0x5C85FF)
    static let accentText = Color(hex: 0x7D9DFF)
    static let working = Color(hex: 0xA87BFF)
    static let workingText = Color(hex: 0xB897FF)
    static let needsYou = Color(hex: 0xFAB838)
    static let green = Color(hex: 0x4DCC85)
    static let red = Color(hex: 0xFF7A7A)
    static let userBubble = Color(hex: 0x2A3A6E)

    static let cardRadius: CGFloat = 13
    static let chipRadius: CGFloat = 9
}

extension Color {
    init(hex: UInt32) {
        self.init(
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255)
    }
}

/// Uppercase section label: 11pt bold, tracking 0.7.
struct SectionLabel: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text.uppercased())
            .font(.system(size: 11, weight: .bold))
            .tracking(0.7)
            .foregroundStyle(Theme.label)
    }
}

/// A tinted chip: colour at 13% fill with a 0.5pt stroke at 35%.
struct TintChip: View {
    let text: String
    var systemImage: String?
    let tint: Color
    var textColor: Color?

    var body: some View {
        HStack(spacing: 4) {
            if let systemImage { Image(systemName: systemImage).font(.system(size: 10, weight: .semibold)) }
            Text(text).font(.system(size: 12, weight: .semibold))
        }
        .foregroundStyle(textColor ?? tint)
        .padding(.horizontal, 9)
        .padding(.vertical, 5)
        .background(tint.opacity(0.13), in: RoundedRectangle(cornerRadius: Theme.chipRadius))
        .overlay(RoundedRectangle(cornerRadius: Theme.chipRadius).stroke(tint.opacity(0.35), lineWidth: 0.5))
    }
}

extension View {
    func cardSurface(_ fill: Color = Theme.card, radius: CGFloat = Theme.cardRadius) -> some View {
        background(fill, in: RoundedRectangle(cornerRadius: radius))
            .overlay(RoundedRectangle(cornerRadius: radius).stroke(Theme.border, lineWidth: 0.5))
    }
}

/// A chat message: yours on the right in blue, the captain's or agent's on the left.
struct ChatBubble: View {
    let message: ChatMessage

    var body: some View {
        HStack {
            if message.fromUser { Spacer(minLength: 40) }
            Text(message.text)
                .font(.system(size: 14)).foregroundStyle(Theme.text)
                .padding(.horizontal, 12).padding(.vertical, 9)
                .background(message.fromUser ? Theme.userBubble : Theme.card, in: RoundedRectangle(cornerRadius: 14))
                .overlay(RoundedRectangle(cornerRadius: 14)
                    .stroke(message.fromUser ? .clear : Theme.border, lineWidth: 0.5))
            if !message.fromUser { Spacer(minLength: 40) }
        }
    }
}
