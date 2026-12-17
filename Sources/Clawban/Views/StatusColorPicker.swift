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
            RoundedRectangle(cornerRadius: swatchSize * 0.28)
                .fill(resolvedColor.gradient)
                .overlay(
                    RoundedRectangle(cornerRadius: swatchSize * 0.28)
                        .strokeBorder(hovering || open ? Theme.accent : Theme.hairlineStrong.opacity(0.75),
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
                    .uiFont(size: 12.5, weight: .semibold)
                    .foregroundStyle(Theme.text)
                if let subtitle {
                    Text(subtitle)
                        .uiFont(size: 11)
                        .foregroundStyle(Theme.textDim)
                }
            }

            LazyVGrid(columns: Array(repeating: GridItem(.fixed(24), spacing: 6), count: 6), spacing: 6) {
                ForEach(StatusColorPresets.all) { preset in
                    let isSelected = normalizedCustom == preset.hex
                    Button {
                        hexDraft = preset.hex
                        onSelectHex(preset.hex)
                    } label: {
                        let color = Color(hex: preset.hex) ?? .gray
                        RoundedRectangle(cornerRadius: 6)
                            .fill(color.gradient)
                            .frame(width: 24, height: 24)
                            .overlay {
                                if isSelected {
                                    Image(systemName: "checkmark")
                                        .font(.system(size: 10, weight: .bold))
                                        .foregroundStyle(Theme.onColor(color))
                                }
                            }
                            .overlay(
                                RoundedRectangle(cornerRadius: 6)
                                    .strokeBorder(isSelected ? Theme.text.opacity(0.6) : Theme.hairlineStrong.opacity(0.5),
                                                  lineWidth: isSelected ? 1.25 : 0.5)
                            )
                    }
                    .buttonStyle(.plain)
                    .help("\(preset.name) (\(preset.hex))")
                    .accessibilityLabel(preset.name)
                }
            }

            Divider()

            HStack(spacing: 8) {
                ColorPicker("Custom", selection: colorBinding, supportsOpacity: false)
                    .labelsHidden()
                    .help("Pick any color")
                TextField("#RRGGBB", text: $hexDraft)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(size: 11.5, design: .monospaced))
                    .frame(width: 96)
                    .onSubmit { applyDraft() }
                Button("Apply") { applyDraft() }
                    .controlSize(.small)
                    .disabled(HexColor.normalize(hexDraft) == nil || HexColor.normalize(hexDraft) == normalizedCustom)
            }

            if normalizedCustom != nil {
                Divider()
                Button {
                    onSelectHex(nil)
                    hexDraft = fallbackColor.hexString ?? ""
                } label: {
                    HStack(spacing: 6) {
                        RoundedRectangle(cornerRadius: 3)
                            .fill(fallbackColor.gradient)
                            .overlay(RoundedRectangle(cornerRadius: 3).strokeBorder(Theme.hairlineStrong.opacity(0.6), lineWidth: 0.5))
                            .frame(width: 11, height: 11)
                        Text(resetLabel)
                            .uiFont(size: 12)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .foregroundStyle(Theme.textDim)
            }
        }
        .padding(12)
        .frame(width: 210)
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
