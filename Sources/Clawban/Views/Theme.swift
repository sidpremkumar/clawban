import SwiftUI

/// Dark, dense look modeled on Yardmaster: black canvas, slightly lifted columns,
/// cards with hairline borders, colored accents for state.
enum Theme {
    static let canvas = Color(red: 0.031, green: 0.031, blue: 0.039)       // #08080A
    static let sidebar = Color(red: 0.043, green: 0.043, blue: 0.051)      // #0B0B0D
    static let column = Color(red: 0.059, green: 0.059, blue: 0.071)       // #0F0F12
    static let card = Color(red: 0.090, green: 0.090, blue: 0.106)         // #17171B
    static let cardHover = Color(red: 0.114, green: 0.114, blue: 0.133)    // #1D1D22
    static let hairline = Color.white.opacity(0.07)
    static let hairlineStrong = Color.white.opacity(0.14)
    static let text = Color.white.opacity(0.92)
    static let textDim = Color.white.opacity(0.55)
    static let textFaint = Color.white.opacity(0.32)

    static let blue = Color(red: 0.36, green: 0.52, blue: 1.0)
    static let indigo = Color(red: 0.42, green: 0.45, blue: 0.95)
    static let amber = Color(red: 0.98, green: 0.72, blue: 0.22)
    static let green = Color(red: 0.30, green: 0.80, blue: 0.52)
    static let purple = Color(red: 0.70, green: 0.48, blue: 0.98)
    static let red = Color(red: 0.96, green: 0.38, blue: 0.38)
    static let cyan = Color(red: 0.25, green: 0.78, blue: 0.88)

    static func roleColor(_ role: ColumnRole) -> Color {
        switch role {
        case .triage: Color.orange
        case .backlog: Color.white.opacity(0.45)
        case .todo: blue
        case .inProgress: amber
        case .review: purple
        case .done: green
        case .canceled: Color.white.opacity(0.3)
        }
    }

    static func accent(for column: BoardColumn) -> Color {
        // Linear boards keep the team's state colors; local boards use the role palette.
        column.linearStateID != nil ? (Color(hex: column.colorHex) ?? roleColor(column.role)) : roleColor(column.role)
    }

    static let springy = Animation.spring(response: 0.32, dampingFraction: 0.78)
    static let snappy = Animation.snappy(duration: 0.22)
}

// MARK: Chips

struct Chip: View {
    var text: String
    var tint: Color? = nil
    var mono = false
    var symbol: String? = nil

    var body: some View {
        HStack(spacing: 3) {
            if let symbol { Image(systemName: symbol).font(.system(size: 9, weight: .semibold)) }
            Text(text).font(mono ? .system(size: 10.5, weight: .semibold, design: .monospaced) : .system(size: 11, weight: .medium))
        }
        .lineLimit(1)
        .foregroundStyle(tint ?? Theme.textDim)
        .padding(.horizontal, 6)
        .padding(.vertical, 2)
        .background((tint ?? .white).opacity(tint == nil ? 0.04 : 0.13), in: RoundedRectangle(cornerRadius: 4))
        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder((tint ?? .white).opacity(tint == nil ? 0.1 : 0.3), lineWidth: 0.5))
    }
}

// MARK: Buttons

struct CardButtonStyle: ButtonStyle {
    var tint: Color? = nil
    var prominent = false
    @State private var hovering = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 11.5, weight: .semibold))
            .foregroundStyle(prominent ? .white : (tint ?? Theme.text))
            .padding(.horizontal, 9)
            .padding(.vertical, 4.5)
            .background(background(configuration.isPressed), in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6)
                .strokeBorder(prominent ? .clear : (tint ?? .white).opacity(hovering ? 0.35 : 0.16), lineWidth: 0.75))
            .scaleEffect(configuration.isPressed ? 0.96 : 1)
            .animation(Theme.snappy, value: configuration.isPressed)
            .animation(Theme.snappy, value: hovering)
            .onHover { hovering = $0 }
    }

    private func background(_ pressed: Bool) -> Color {
        if prominent { return (tint ?? Theme.blue).opacity(pressed ? 0.75 : (hovering ? 1 : 0.88)) }
        return (tint ?? .white).opacity(pressed ? 0.16 : (hovering ? 0.1 : 0.05))
    }
}

// MARK: Effects

// The animated effects (Shimmer, RunningBorder, BreathingGlow, Spinner, PulseDot, LoadingBar) live in
// LayerEffects.swift: they run as Core Animation layers, off the main thread.

// MARK: Formatting

enum Elapsed {
    static func short(_ seconds: TimeInterval) -> String {
        let s = max(0, Int(seconds))
        if s < 60 { return "\(s)s" }
        if s < 3600 { return "\(s / 60)m \(s % 60)s" }
        return "\(s / 3600)h \(s % 3600 / 60)m"
    }

    /// Whole minutes, for labels that tick once a minute: "<1m", "12m", "2h 5m".
    static func minutes(_ seconds: TimeInterval) -> String {
        let s = max(0, Int(seconds))
        if s < 60 { return "<1m" }
        if s < 3600 { return "\(s / 60)m" }
        return "\(s / 3600)h \(s % 3600 / 60)m"
    }
}

// MARK: Panels

extension Theme {
    /// The card panel's slide: quick, barely any overshoot.
    static let panel = Animation.spring(response: 0.28, dampingFraction: 0.86)
}

/// A rounded group of rows, the panel's replacement for a grouped Form section.
struct PanelSection<Content: View>: View {
    var title: String? = nil
    var symbol: String? = nil
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            if let title {
                HStack(spacing: 5) {
                    if let symbol { Image(systemName: symbol) }
                    Text(title.uppercased()).tracking(0.6)
                }
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundStyle(Theme.textFaint)
                .padding(.leading, 2)
            }
            VStack(alignment: .leading, spacing: 10) { content }
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Theme.column, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Theme.hairline, lineWidth: 1))
        }
    }
}

/// A label on the left, a control on the right: one line of a PanelSection.
struct PanelRow<Content: View>: View {
    var label: String
    @ViewBuilder var content: Content

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text(label)
                .font(.system(size: 12))
                .foregroundStyle(Theme.textDim)
                .frame(width: 64, alignment: .leading)
            content
            Spacer(minLength: 0)
        }
    }
}

/// Plain text field drawn as a dark inset well, so it reads as editable inside a PanelSection.
struct PanelFieldStyle: ViewModifier {
    var focused = false
    func body(content: Content) -> some View {
        content
            .textFieldStyle(.plain)
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .background(Theme.canvas, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6)
                .strokeBorder(focused ? Theme.blue.opacity(0.6) : Theme.hairlineStrong, lineWidth: 1))
    }
}

extension View {
    func panelField(focused: Bool = false) -> some View { modifier(PanelFieldStyle(focused: focused)) }
}
