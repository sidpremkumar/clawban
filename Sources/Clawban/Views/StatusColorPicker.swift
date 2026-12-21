import SwiftUI

/// Curated swatches for status/column colors (Linear-friendly and theme-friendly tones).
enum StatusColorPresets {
    struct Swatch: Identifiable {
        var name: String
        var hex: String
        var id: String { hex }
    }

    static let all: [Swatch] = [
        Swatch(name: "Slate", hex: "#95A2B3"),
        Swatch(name: "Stone", hex: "#8E8E93"),
        Swatch(name: "Blue", hex: "#3B82F6"),
        Swatch(name: "Cyan", hex: "#26B5CE"),
        Swatch(name: "Teal", hex: "#14B8A6"),
        Swatch(name: "Green", hex: "#22C55E"),
        Swatch(name: "Yellow", hex: "#F2C94C"),
        Swatch(name: "Orange", hex: "#F2994A"),
        Swatch(name: "Red", hex: "#EB5757"),
        Swatch(name: "Pink", hex: "#EC4899"),
        Swatch(name: "Purple", hex: "#A855F7"),
        Swatch(name: "Indigo", hex: "#5E6AD2"),
    ]
}

/// Clickable status color swatch that opens a popover to pick a preset, custom color, or hex value, and reset.
struct StatusColorPickerButton: View {
    var title: String
    /// The resolved color currently shown on screen.
    var resolvedColor: Color
    /// The user's explicit hex override, or nil when using the default/synced color.
    var customHex: String?
    /// The color that Reset restores.
    var fallbackColor: Color
    /// Label for the reset button, e.g. "Reset to Linear color" or "Reset to default".
    var resetLabel: String
    /// Optional status subtitle shown under the title (e.g. "Synced from Linear (#F2C94C)").
    var subtitle: String? = nil
    var swatchSize: CGFloat = 14
    var onSelectHex: (String?) -> Void

    @State private var open = false
    @State private var hovering = false

    var body: some View {
        Button { open.toggle() } label: {
            Circle()
                .fill(resolvedColor)
                .overlay(
                    Circle()
                        .strokeBorder(hovering || open ? Theme.focusRing : Theme.hairlineStrong.opacity(0.75),
                                      lineWidth: hovering || open ? 1.25 : 0.75)
                )
                .frame(width: swatchSize, height: swatchSize)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help("Change \(title) color")
        .accessibilityLabel("Change \(title) color")
        .popover(isPresented: $open, arrowEdge: .bottom) {
            StatusColorPopover(
                title: title,
                resolvedColor: resolvedColor,
                customHex: customHex,
                fallbackColor: fallbackColor,
                resetLabel: resetLabel,
                subtitle: subtitle,
                onSelectHex: onSelectHex
            )
        }
    }
}

/// Popover body for picking a status/column color (presets, macOS ColorPicker, hex input, and reset).
struct StatusColorPopover: View {
    var title: String
    var resolvedColor: Color
    var customHex: String?
    var fallbackColor: Color
    var resetLabel: String
    var subtitle: String? = nil
    var onSelectHex: (String?) -> Void

    @State private var hexDraft = ""

    private var normalizedCustom: String? { HexColor.normalize(customHex) }

    private var presetRows: [[StatusColorPresets.Swatch]] {
        let all = StatusColorPresets.all
        return stride(from: 0, to: all.count, by: 6).map { start in
            Array(all[start..<min(start + 6, all.count)])
        }
    }

    private var colorBinding: Binding<Color> {
        Binding(
            get: { resolvedColor },
            set: { newColor in
                if let hex = newColor.hexString {
                    hexDraft = hex
                    onSelectHex(hex)
                }
            }
        )
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .dsFont(.body, weight: .semibold)
                    .foregroundStyle(Theme.text)
                if let subtitle {
                    Text(subtitle)
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                }
            }

            // Non-lazy 6x2 grid avoids macOS 26 LazyVGrid overhead inside popovers.
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(presetRows.enumerated()), id: \.offset) { _, row in
                    HStack(spacing: 6) {
                        ForEach(row) { preset in
                            let isSelected = normalizedCustom == preset.hex
                            Button {
                                hexDraft = preset.hex
                                onSelectHex(preset.hex)
                            } label: {
                                let color = Color(hex: preset.hex) ?? .gray
                                RoundedRectangle(cornerRadius: DS.Radius.md)
                                    .fill(color)
                                    .frame(width: 24, height: 24)
                                    .overlay {
                                        if isSelected {
                                            Image(systemName: "checkmark")
                                                .dsFont(.micro, weight: .bold)
                                                .foregroundStyle(Theme.onColor(color))
                                        }
                                    }
                                    .overlay(
                                        RoundedRectangle(cornerRadius: DS.Radius.md)
                                            .strokeBorder(isSelected ? Theme.text.opacity(0.65) : Theme.hairlineStrong.opacity(0.5),
                                                          lineWidth: isSelected ? 1.25 : 0.5)
                                    )
                            }
                            .buttonStyle(.plain)
                            .help("\(preset.name) (\(preset.hex))")
                            .accessibilityLabel(preset.name)
                        }
                    }
                }
            }

            SettingsCardDivider()

            HStack(spacing: 8) {
                ColorPicker("Custom", selection: colorBinding, supportsOpacity: false)
                    .labelsHidden()
                    .help("Pick any color")
                TextField("#RRGGBB", text: $hexDraft)
                    .dsFont(.mono)
                    .panelField(verticalPadding: 4)
                    .frame(width: 92)
                    .onSubmit { applyDraft() }
                Button("Apply") { applyDraft() }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .disabled(HexColor.normalize(hexDraft) == nil || HexColor.normalize(hexDraft) == normalizedCustom)
            }

            if normalizedCustom != nil {
                SettingsCardDivider()
                Button {
                    onSelectHex(nil)
                    hexDraft = fallbackColor.hexString ?? ""
                } label: {
                    HStack(spacing: 6) {
                        StatusDot(color: fallbackColor, size: 9)
                        Text(resetLabel)
                            .dsFont(.meta)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .foregroundStyle(Theme.textDim)
            }
        }
        .padding(12)
        .frame(width: 214)
        .background(Theme.column)
        .onAppear {
            hexDraft = normalizedCustom ?? resolvedColor.hexString ?? ""
        }
        .onChange(of: customHex) { _, newValue in
            if let hex = HexColor.normalize(newValue) {
                hexDraft = hex
            }
        }
    }

    private func applyDraft() {
        guard let normalized = HexColor.normalize(hexDraft) else { return }
        hexDraft = normalized
        onSelectHex(normalized)
    }
}

/// Convenience wrapper for a `BoardColumn`, computing its Linear provenance and reset label automatically.
struct ColumnColorPopover: View {
    var column: BoardColumn
    var onSelectHex: (String?) -> Void

    private var syncLinear: Bool { ThemeStore.shared.syncLinearStatusColors }

    private var hasLinearColor: Bool {
        syncLinear && column.syncedColorHex != nil
    }

    private var subtitle: String? {
        if column.customColorHex != nil {
            if let synced = column.syncedColorHex, syncLinear {
                return "Custom (Linear: \(synced))"
            }
            return "Custom color"
        }
        if let synced = column.syncedColorHex, syncLinear {
            return "Synced from Linear (\(synced))"
        }
        return "Default \(column.role.label) color"
    }

    var body: some View {
        StatusColorPopover(
            title: column.name,
            resolvedColor: Theme.accent(for: column),
            customHex: column.customColorHex,
            fallbackColor: Theme.defaultAccent(for: column),
            resetLabel: hasLinearColor ? "Reset to Linear color" : "Reset to default",
            subtitle: subtitle,
            onSelectHex: onSelectHex
        )
    }
}
