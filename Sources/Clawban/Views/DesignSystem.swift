import SwiftUI

/// Clawban's Linear × Maple design system tokens and shared chrome primitives.
enum DS {
    /// Strict 3-stop radius scale shared across native SwiftUI views and Canvas HTML.
    enum Radius {
        /// Badges, compact pills, status chips, and icon hover targets.
        static let sm: CGFloat = 4
        /// Buttons, text inputs, tabs, and inline fields.
        static let md: CGFloat = 6
        /// Cards, panel sections, modals, and canvas containers.
        static let lg: CGFloat = 8
    }

    /// Strict 5-role typography scale built on `.uiFont` so `UIZoom` (`⌘+`/`⌘-`) scales every text and icon.
    enum TypeRole: CaseIterable, Equatable, Sendable {
        /// Section & workspace titles (14pt semibold).
        case title
        /// Primary reading text and controls (12.5pt regular; pass `weight: .medium` when needed).
        case body
        /// Secondary labels, tabs, and button text (11pt medium).
        case meta
        /// IDs, timestamps, counts, and KPIs (11pt medium monospaced tabular).
        case mono
        /// Compact badges and dense chips (10pt semibold).
        case micro

        var pointSize: CGFloat {
            switch self {
            case .title: 14
            case .body: 12.5
            case .meta: 11
            case .mono: 11
            case .micro: 10
            }
        }

        var defaultWeight: Font.Weight {
            switch self {
            case .title: .semibold
            case .body: .regular
            case .meta: .medium
            case .mono: .medium
            case .micro: .semibold
            }
        }

        var design: Font.Design? {
            self == .mono ? .monospaced : nil
        }

        var isTabular: Bool {
            self == .mono
        }
    }

    /// Zoom-aware chrome bar heights so `UIZoom` never clips text or icons.
    enum BarHeight {
        static let telemetryStripBase: CGFloat = 32
        static let workspaceHeaderBase: CGFloat = 36
        static let sheetBarBase: CGFloat = 44

        static func telemetryStrip(scale: Double = 1) -> CGFloat {
            UIZoom.scaled(telemetryStripBase, by: scale)
        }

        static func workspaceHeader(scale: Double = 1) -> CGFloat {
            UIZoom.scaled(workspaceHeaderBase, by: scale)
        }

        static func sheetBar(scale: Double = 1) -> CGFloat {
            UIZoom.scaled(sheetBarBase, by: scale)
        }
    }

    /// 3-tier button hierarchy: one `.primary` CTA per view, `.secondary` hairline actions, `.icon` ghost targets.
    enum ButtonTier: CaseIterable, Equatable, Sendable {
        /// Solid accent or semantic CTA (1 per view) with automatic WCAG-safe contrasting ink.
        case primary
        /// 1px hairline border, quiet hover fill, optional semantic text tint (e.g. hairline amber/red).
        case secondary
        /// 24×24 scaled ghost hover target for toolbar/header/row icon buttons.
        case icon
    }
}

extension View {
    /// Applies a tokenized `DS.TypeRole` strictly via `.uiFont` so `UIZoom` (`⌘+`/`⌘-`) scales every label and icon.
    func dsFont(_ role: DS.TypeRole, weight: Font.Weight? = nil, tabular: Bool? = nil) -> some View {
        let resolvedWeight = weight ?? role.defaultWeight
        let useTabular = tabular ?? role.isTabular
        return uiFont(size: role.pointSize, weight: resolvedWeight, design: role.design) { font in
            useTabular ? font.monospacedDigit() : font
        }
    }
}

// MARK: Buttons

/// Unified 3-tier button style backing `.primary`, `.secondary`, and `.icon` controls across Clawban.
struct ActionButtonStyle: ButtonStyle {
    var tier: DS.ButtonTier = .secondary
    var tint: Color? = nil
    var isSelected: Bool = false

    func makeBody(configuration: Configuration) -> some View {
        ActionButtonBody(configuration: configuration, tier: tier, tint: tint, isSelected: isSelected)
    }
}

/// Separate view owning `@State` hover & `@Environment` zoom/enabled state so delegating styles (like `CardButtonStyle`)
/// preserve hover animations across SwiftUI re-renders.
private struct ActionButtonBody: View {
    let configuration: ButtonStyleConfiguration
    let tier: DS.ButtonTier
    let tint: Color?
    let isSelected: Bool

    @Environment(\.uiTextScale) private var textScale
    @Environment(\.isEnabled) private var isEnabled
    @State private var hovering = false

    var body: some View {
        switch tier {
        case .primary:
            let bg = tint ?? Theme.accent
            let fg: Color = tint != nil ? Theme.onColor(bg) : Theme.accentForeground
            configuration.label
                .dsFont(.meta, weight: .semibold)
                .foregroundStyle(fg)
                .padding(.horizontal, 10)
                .padding(.vertical, 4.5)
                .background(
                    bg.opacity(configuration.isPressed ? 0.78 : (hovering ? 1.0 : 0.90)),
                    in: RoundedRectangle(cornerRadius: DS.Radius.md)
                )
                .contentShape(RoundedRectangle(cornerRadius: DS.Radius.md))
                .opacity(isEnabled ? 1 : 0.45)
                .scaleEffect(configuration.isPressed ? 0.97 : 1)
                .animation(Theme.snappy, value: configuration.isPressed)
                .animation(Theme.snappy, value: hovering)
                .onHover { hovering = $0 }

        case .secondary:
            let borderColor: Color = {
                if let tint {
                    return tint.opacity(hovering || isSelected ? 0.48 : 0.30)
                }
                return hovering || isSelected ? Theme.selectionBorder : Theme.hairlineStrong
            }()
            let fillColor: Color = {
                if let tint {
                    return tint.opacity(configuration.isPressed ? 0.16 : (hovering || isSelected ? 0.10 : 0.05))
                }
                if isSelected && !configuration.isPressed { return Theme.selectionFill }
                return Theme.ink.opacity(configuration.isPressed ? 0.12 : (hovering ? 0.08 : 0.03))
            }()
            configuration.label
                .dsFont(.meta, weight: .semibold)
                .foregroundStyle(tint ?? Theme.text)
                .padding(.horizontal, 9)
                .padding(.vertical, 4.5)
                .background(fillColor, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(
                    RoundedRectangle(cornerRadius: DS.Radius.md)
                        .strokeBorder(borderColor, lineWidth: 1)
                )
                .contentShape(RoundedRectangle(cornerRadius: DS.Radius.md))
                .opacity(isEnabled ? 1 : 0.45)
                .scaleEffect(configuration.isPressed ? 0.97 : 1)
                .animation(Theme.snappy, value: configuration.isPressed)
                .animation(Theme.snappy, value: hovering)
                .onHover { hovering = $0 }

        case .icon:
            let side = UIZoom.scaled(24, by: textScale)
            let fg: Color = {
                if let tint { return hovering || isSelected ? tint : tint.opacity(0.85) }
                return hovering || isSelected ? Theme.text : Theme.textDim
            }()
            let bg: Color = {
                if isSelected {
                    if let tint {
                        return tint.opacity(configuration.isPressed ? 0.22 : (hovering ? 0.18 : 0.14))
                    }
                    return configuration.isPressed ? Theme.ink.opacity(0.16) : Theme.selectionFill
                }
                return (tint ?? Theme.ink).opacity(configuration.isPressed ? 0.14 : (hovering ? 0.09 : 0))
            }()
            let border: Color = isSelected ? (tint?.opacity(0.45) ?? Theme.selectionBorder) : .clear
            configuration.label
                .dsFont(.meta, weight: .semibold)
                .foregroundStyle(fg)
                .frame(width: side, height: side)
                .background(bg, in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                .overlay(
                    RoundedRectangle(cornerRadius: DS.Radius.sm)
                        .strokeBorder(border, lineWidth: 1)
                )
                .contentShape(RoundedRectangle(cornerRadius: DS.Radius.sm))
                .opacity(isEnabled ? 1 : 0.4)
                .animation(Theme.snappy, value: configuration.isPressed)
                .animation(Theme.snappy, value: hovering)
                .onHover { hovering = $0 }
        }
    }
}

// MARK: Shared Chrome

/// Unified 36pt zoom-scaled hairline workspace header used by Bridge, Shipping Yard, Mission Workbench, MatePanel,
/// and PR Review.
struct WorkspaceHeader<Leading: View, Trailing: View>: View {
    @Environment(\.uiTextScale) private var textScale
    var leading: Leading
    var trailing: Trailing

    init(
        @ViewBuilder leading: () -> Leading,
        @ViewBuilder trailing: () -> Trailing
    ) {
        self.leading = leading()
        self.trailing = trailing()
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                leading
                Spacer(minLength: 8)
                trailing
            }
            .padding(.horizontal, 12)
            .frame(minHeight: DS.BarHeight.workspaceHeader(scale: textScale))
            .background(Theme.toolbar)

            Rectangle()
                .fill(Theme.hairline)
                .frame(height: 1)
        }
    }
}

extension WorkspaceHeader where Trailing == EmptyView {
    init(@ViewBuilder leading: () -> Leading) {
        self.leading = leading()
        self.trailing = EmptyView()
    }
}

/// Unified 44pt zoom-scaled hairline sheet chrome: top header bar, flat body, and 44pt footer bar with a single
/// right-aligned Primary CTA.
struct SheetChrome<HeaderAccessory: View, Content: View, FooterLeading: View>: View {
    @Environment(\.uiTextScale) private var textScale
    var title: String
    var systemImage: String? = nil
    var subtitle: String? = nil
    var cancelTitle: String? = "Cancel"
    var cancelShortcut: KeyboardShortcut? = nil
    var onCancel: (() -> Void)? = nil
    var primaryTitle: String
    var primaryTint: Color? = nil
    var primaryDisabled: Bool = false
    var primaryShortcut: KeyboardShortcut? = nil
    var primaryHelp: String? = nil
    var onPrimary: () -> Void
    var headerAccessory: HeaderAccessory
    var bodyContent: Content
    var footerLeading: FooterLeading

    init(
        title: String,
        systemImage: String? = nil,
        subtitle: String? = nil,
        cancelTitle: String? = "Cancel",
        cancelShortcut: KeyboardShortcut? = nil,
        onCancel: (() -> Void)? = nil,
        primaryTitle: String,
        primaryTint: Color? = nil,
        primaryDisabled: Bool = false,
        primaryShortcut: KeyboardShortcut? = nil,
        primaryHelp: String? = nil,
        onPrimary: @escaping () -> Void,
        @ViewBuilder headerAccessory: () -> HeaderAccessory,
        @ViewBuilder body: () -> Content,
        @ViewBuilder footerLeading: () -> FooterLeading
    ) {
        self.title = title
        self.systemImage = systemImage
        self.subtitle = subtitle
        self.cancelTitle = cancelTitle
        self.cancelShortcut = cancelShortcut
        self.onCancel = onCancel
        self.primaryTitle = primaryTitle
        self.primaryTint = primaryTint
        self.primaryDisabled = primaryDisabled
        self.primaryShortcut = primaryShortcut
        self.primaryHelp = primaryHelp
        self.onPrimary = onPrimary
        self.headerAccessory = headerAccessory()
        self.bodyContent = body()
        self.footerLeading = footerLeading()
    }

    var body: some View {
        let barHeight = DS.BarHeight.sheetBar(scale: textScale)
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    if let systemImage {
                        Label(title, systemImage: systemImage)
                            .dsFont(.title)
                            .foregroundStyle(Theme.text)
                    } else {
                        Text(title)
                            .dsFont(.title)
                            .foregroundStyle(Theme.text)
                    }
                    if let subtitle, !subtitle.isEmpty {
                        Text(subtitle)
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 8)
                headerAccessory
            }
            .padding(.horizontal, 16)
            .padding(.vertical, subtitle == nil ? 0 : 8)
            .frame(minHeight: barHeight)
            .background(Theme.toolbar)

            Rectangle()
                .fill(Theme.hairline)
                .frame(height: 1)

            bodyContent
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .background(Theme.canvas)

            Rectangle()
                .fill(Theme.hairline)
                .frame(height: 1)

            HStack(spacing: 8) {
                footerLeading
                Spacer(minLength: 8)
                if let cancelTitle, let onCancel {
                    Button(cancelTitle, action: onCancel)
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .keyboardShortcut(cancelShortcut)
                }
                Button(primaryTitle, action: onPrimary)
                    .buttonStyle(ActionButtonStyle(tier: .primary, tint: primaryTint))
                    .keyboardShortcut(primaryShortcut)
                    .disabled(primaryDisabled)
                    .help(primaryHelp ?? "")
            }
            .padding(.horizontal, 16)
            .frame(minHeight: barHeight)
            .background(Theme.toolbar)
        }
        .background(Theme.canvas)
    }
}

extension SheetChrome where HeaderAccessory == EmptyView, FooterLeading == EmptyView {
    init(
        title: String,
        systemImage: String? = nil,
        subtitle: String? = nil,
        cancelTitle: String? = "Cancel",
        cancelShortcut: KeyboardShortcut? = nil,
        onCancel: (() -> Void)? = nil,
        primaryTitle: String,
        primaryTint: Color? = nil,
        primaryDisabled: Bool = false,
        primaryShortcut: KeyboardShortcut? = nil,
        primaryHelp: String? = nil,
        onPrimary: @escaping () -> Void,
        @ViewBuilder body: () -> Content
    ) {
        self.init(
            title: title,
            systemImage: systemImage,
            subtitle: subtitle,
            cancelTitle: cancelTitle,
            cancelShortcut: cancelShortcut,
            onCancel: onCancel,
            primaryTitle: primaryTitle,
            primaryTint: primaryTint,
            primaryDisabled: primaryDisabled,
            primaryShortcut: primaryShortcut,
            primaryHelp: primaryHelp,
            onPrimary: onPrimary,
            headerAccessory: { EmptyView() },
            body: body,
            footerLeading: { EmptyView() }
        )
    }
}

extension SheetChrome where HeaderAccessory == EmptyView {
    init(
        title: String,
        systemImage: String? = nil,
        subtitle: String? = nil,
        cancelTitle: String? = "Cancel",
        cancelShortcut: KeyboardShortcut? = nil,
        onCancel: (() -> Void)? = nil,
        primaryTitle: String,
        primaryTint: Color? = nil,
        primaryDisabled: Bool = false,
        primaryShortcut: KeyboardShortcut? = nil,
        primaryHelp: String? = nil,
        onPrimary: @escaping () -> Void,
        @ViewBuilder body: () -> Content,
        @ViewBuilder footerLeading: () -> FooterLeading
    ) {
        self.init(
            title: title,
            systemImage: systemImage,
            subtitle: subtitle,
            cancelTitle: cancelTitle,
            cancelShortcut: cancelShortcut,
            onCancel: onCancel,
            primaryTitle: primaryTitle,
            primaryTint: primaryTint,
            primaryDisabled: primaryDisabled,
            primaryShortcut: primaryShortcut,
            primaryHelp: primaryHelp,
            onPrimary: onPrimary,
            headerAccessory: { EmptyView() },
            body: body,
            footerLeading: footerLeading
        )
    }
}

extension SheetChrome where FooterLeading == EmptyView {
    init(
        title: String,
        systemImage: String? = nil,
        subtitle: String? = nil,
        cancelTitle: String? = "Cancel",
        cancelShortcut: KeyboardShortcut? = nil,
        onCancel: (() -> Void)? = nil,
        primaryTitle: String,
        primaryTint: Color? = nil,
        primaryDisabled: Bool = false,
        primaryShortcut: KeyboardShortcut? = nil,
        primaryHelp: String? = nil,
        onPrimary: @escaping () -> Void,
        @ViewBuilder headerAccessory: () -> HeaderAccessory,
        @ViewBuilder body: () -> Content
    ) {
        self.init(
            title: title,
            systemImage: systemImage,
            subtitle: subtitle,
            cancelTitle: cancelTitle,
            cancelShortcut: cancelShortcut,
            onCancel: onCancel,
            primaryTitle: primaryTitle,
            primaryTint: primaryTint,
            primaryDisabled: primaryDisabled,
            primaryShortcut: primaryShortcut,
            primaryHelp: primaryHelp,
            onPrimary: onPrimary,
            headerAccessory: headerAccessory,
            body: body,
            footerLeading: { EmptyView() }
        )
    }
}

// MARK: Indicators & Badges

/// Flat 7pt status dot with zero gradient.
struct StatusDot: View {
    var color: Color
    var size: CGFloat = 7

    var body: some View {
        Circle()
            .fill(color)
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// Compact 4pt-radius tabular monospace badge for identifiers, counts, SHAs, and durations.
struct MonoBadge: View {
    var text: String
    var tint: Color? = nil
    var truncationMode: Text.TruncationMode = .tail

    var body: some View {
        let base = tint ?? Theme.ink
        Text(verbatim: text)
            .dsFont(.mono)
            .lineLimit(1)
            .truncationMode(truncationMode)
            .foregroundStyle(tint ?? Theme.textDim)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(
                base.opacity(tint == nil ? (Theme.isDark ? 0.05 : 0.06) : (Theme.isDark ? 0.13 : 0.12)),
                in: RoundedRectangle(cornerRadius: DS.Radius.sm)
            )
            .overlay(
                RoundedRectangle(cornerRadius: DS.Radius.sm)
                    .strokeBorder(base.opacity(tint == nil ? (Theme.isDark ? 0.10 : 0.14) : 0.30), lineWidth: 0.5)
            )
    }
}
