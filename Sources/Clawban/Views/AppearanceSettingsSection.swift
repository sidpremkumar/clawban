import SwiftUI

/// Settings → Appearance: sync Clawban's colors with T3 Code's active theme (including custom themes) or pick a preset.
struct AppearanceSettingsSection: View {
    @Environment(ThemeStore.self) private var themes
    @AppStorage(Theme.statusColorsKey) private var statusColors = false
    @AppStorage(Theme.loudWorkingKey) private var loudWorking = false
    @State private var showStatusColors = false

    private struct Option: Identifiable {
        var id: String
        var title: String
        var subtitle: String? = nil
    }

    private var swatchOptions: [Option] {
        var list = [
            Option(id: ThemeStore.syncSelection, title: "Sync with T3"),
            Option(id: T3BuiltInThemes.classicID, title: "Classic"),
        ]
        for preset in T3BuiltInThemes.all {
            list.append(Option(id: preset.id, title: preset.name))
        }
        for custom in themes.customThemes {
            list.append(Option(id: custom.id, title: custom.name))
        }
        return list
    }

    private var swatchRows: [[Option]] {
        let cols = 4
        let opts = swatchOptions
        return stride(from: 0, to: opts.count, by: cols).map { start in
            Array(opts[start..<min(start + cols, opts.count)])
        }
    }

    var body: some View {
        @Bindable var themes = themes
        SettingsCard(
            section: .appearance,
            footer: "Sync with T3 Code follows your active T3 theme, light/dark appearance, split light/dark halves, "
                + "and custom themes in ~/.t3/userdata/themes."
        ) {
            SettingsLabeledRow(label: "Theme") {
                Picker("Theme", selection: $themes.selection) {
                    Text("Sync with T3 Code").tag(ThemeStore.syncSelection)
                    Divider()
                    Text("Clawban Classic").tag(T3BuiltInThemes.classicID)
                    ForEach(T3BuiltInThemes.all) { preset in
                        Text(preset.name).tag(preset.id)
                    }
                    if !themes.customThemes.isEmpty {
                        Divider()
                        ForEach(themes.customThemes) { custom in
                            Text(custom.name).tag(custom.id)
                        }
                    }
                }
                .labelsHidden()
                .frame(maxWidth: 220)
            }

            // Non-lazy chunked rows avoid macOS 26 ScrollView + LazyVGrid CPU/freeze hazards.
            VStack(alignment: .leading, spacing: 8) {
                ForEach(Array(swatchRows.enumerated()), id: \.offset) { _, row in
                    HStack(spacing: 8) {
                        ForEach(row) { opt in
                            ThemeSwatchTile(
                                title: opt.title,
                                palette: themes.previewPalette(for: opt.id),
                                selected: themes.selection == opt.id,
                                syncedBadge: opt.id == ThemeStore.syncSelection
                            ) {
                                themes.selection = opt.id
                            }
                            .frame(maxWidth: .infinity)
                        }
                        if row.count < 4 {
                            ForEach(0..<(4 - row.count), id: \.self) { _ in
                                Color.clear.frame(maxWidth: .infinity).frame(height: 1)
                            }
                        }
                    }
                }
            }
            .padding(.vertical, 2)

            if themes.isSyncingWithT3 {
                HStack(spacing: 8) {
                    StatusDot(color: themes.palette.accent, size: 7)
                    Text(themes.syncStatusText)
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                    Spacer()
                    Button("Refresh") { themes.refreshFromT3() }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
            }

            if themes.selectionSupportsAppearancePicker {
                SettingsCardDivider()
                SettingsLabeledRow(label: "Appearance") {
                    Picker("Appearance", selection: $themes.appearanceMode) {
                        ForEach(AppearanceMode.allCases, id: \.self) { mode in
                            Text(mode.label).tag(mode)
                        }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .frame(width: 220)
                }
            }

            SettingsCardDivider()

            Toggle("Color columns and cards by status", isOn: $statusColors)
                .dsFont(.body)
                .help("Tints each column and its cards in the column's color: Backlog, To Do, In Progress and so on.")

            Toggle("Sync status colors from Linear", isOn: $themes.syncLinearStatusColors)
                .dsFont(.body)
                .help("Uses each workflow state's color from Linear when available. Columns you customize keep their own color.")

            DisclosureGroup(isExpanded: $showStatusColors) {
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(ColumnRole.allCases) { role in
                        HStack(spacing: 8) {
                            Text(role.label)
                                .dsFont(.body)
                                .foregroundStyle(Theme.text)
                            Spacer()
                            if let hex = themes.customRoleColorHex(for: role) {
                                MonoBadge(text: hex)
                            }
                            StatusColorPickerButton(
                                title: role.label,
                                resolvedColor: Theme.roleColor(role),
                                customHex: themes.customRoleColorHex(for: role),
                                fallbackColor: Theme.defaultRoleColor(role),
                                resetLabel: "Reset to theme default",
                                subtitle: themes.customRoleColorHex(for: role) != nil ? "Custom default" : "Theme default"
                            ) { hex in
                                themes.setCustomRoleColor(hex, for: role)
                            }
                        }
                    }
                    if themes.hasCustomRoleColors {
                        HStack {
                            Spacer()
                            Button("Reset All to Theme Defaults") { themes.resetCustomRoleColors() }
                                .buttonStyle(ActionButtonStyle(tier: .secondary))
                        }
                    }
                }
                .padding(.top, 6)
            } label: {
                HStack(spacing: 8) {
                    Text("Default status colors")
                        .dsFont(.body)
                        .foregroundStyle(Theme.text)
                    Spacer()
                    HStack(spacing: 5) {
                        ForEach(ColumnRole.allCases) { role in
                            StatusDot(color: Theme.roleColor(role), size: 8)
                        }
                    }
                }
            }

            SettingsCardDivider()

            Toggle("Animated border while an agent is working", isOn: $loudWorking)
                .dsFont(.body)
                .help("A light circles the border of a card an agent is working on.")
        }
        .onAppear { themes.refreshFromT3() }
    }
}

private struct ThemeSwatchTile: View {
    var title: String
    var palette: ThemePalette
    var selected: Bool
    var syncedBadge: Bool
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 4) {
                // Mini board preview: sidebar on the left, two lifted cards + accent bar on the right.
                HStack(spacing: 3) {
                    RoundedRectangle(cornerRadius: 2)
                        .fill(palette.sidebar)
                        .frame(width: 14)
                    VStack(alignment: .leading, spacing: 3) {
                        RoundedRectangle(cornerRadius: 1.5)
                            .fill(palette.accent)
                            .frame(width: 24, height: 4)
                        RoundedRectangle(cornerRadius: 2)
                            .fill(palette.card)
                            .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(palette.hairline, lineWidth: 0.5))
                            .frame(height: 10)
                        RoundedRectangle(cornerRadius: 2)
                            .fill(palette.card)
                            .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(palette.hairline, lineWidth: 0.5))
                            .frame(height: 8)
                    }
                    .padding(3)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.column, in: RoundedRectangle(cornerRadius: 3))
                }
                .padding(4)
                .frame(height: 40)
                .background(palette.canvas, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(
                    RoundedRectangle(cornerRadius: DS.Radius.md)
                        .strokeBorder(selected ? Theme.focusRing : palette.hairlineStrong, lineWidth: selected ? 1.75 : 1)
                )

                HStack(spacing: 3) {
                    if syncedBadge {
                        Image(systemName: "arrow.triangle.2.circlepath")
                            .dsFont(.micro)
                            .foregroundStyle(selected ? Theme.text : Theme.textFaint)
                    }
                    Text(title)
                        .dsFont(.meta, weight: selected ? .semibold : .regular)
                        .foregroundStyle(selected ? Theme.text : Theme.textDim)
                        .lineLimit(1)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// View → Theme menu for quick switching without opening Settings.
struct ThemeCommands: Commands {
    @Bindable var themes: ThemeStore

    var body: some Commands {
        CommandGroup(after: .toolbar) {
            Menu("Theme") {
                Picker("Theme", selection: $themes.selection) {
                    Text("Sync with T3 Code").tag(ThemeStore.syncSelection)
                    Divider()
                    Text("Clawban Classic").tag(T3BuiltInThemes.classicID)
                    ForEach(T3BuiltInThemes.all) { preset in
                        Text(preset.name).tag(preset.id)
                    }
                    if !themes.customThemes.isEmpty {
                        Divider()
                        ForEach(themes.customThemes) { custom in
                            Text(custom.name).tag(custom.id)
                        }
                    }
                }
                .pickerStyle(.inline)

                if themes.selectionSupportsAppearancePicker {
                    Divider()
                    Picker("Appearance", selection: $themes.appearanceMode) {
                        ForEach(AppearanceMode.allCases, id: \.self) { mode in
                            Text(mode.label).tag(mode)
                        }
                    }
                    .pickerStyle(.inline)
                }
            }
        }
    }
}
