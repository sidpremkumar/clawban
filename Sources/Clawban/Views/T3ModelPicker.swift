import SwiftUI

/// A menu of the models T3 Code offers, grouped by provider. Each names its provider, so the closed menu does too.
/// nil is "not set": `unset` says what happens then.
struct T3ModelPicker: View {
    var title: String
    var unset: String
    var providers: [T3Provider]
    @Binding var selection: T3ModelChoice?

    var body: some View {
        Picker(title, selection: $selection) {
            Text(unset).tag(T3ModelChoice?.none)
            // A saved model T3 no longer lists stays selected and visible.
            if let s = selection, T3Models.name(of: s, in: providers) == nil {
                Text(providers.isEmpty ? s.stored : "\(s.stored) (not available in T3)").tag(Optional(s))
            }
            ForEach(providers) { p in
                let shown = p.models.filter { !$0.hidden || selection == T3ModelChoice(provider: p.id, model: $0.slug) }
                if !shown.isEmpty {
                    Section {
                        ForEach(shown) { m in
                            Text("\(m.name) · \(T3Models.label(of: p, in: providers))").tag(Optional(T3ModelChoice(provider: p.id, model: m.slug)))
                        }
                    }
                }
            }
        }
    }
}

/// Settings → Models: the default model, and one per kind of thread.
struct ModelSettingsSection: View {
    @AppStorage(T3Client.providerDefaultsKey) private var provider = ""
    @AppStorage(T3Client.modelDefaultsKey) private var model = ""
    @AppStorage(T3ThreadRole.mate.defaultsKey) private var mate = ""
    @AppStorage(T3ThreadRole.minion.defaultsKey) private var minion = ""
    @AppStorage(T3ThreadRole.agent.defaultsKey) private var agent = ""
    @AppStorage(RuntimeRegistry.rexEnabledKey) private var rexEnabled = false
    @State private var providers: [T3Provider] = []

    /// Hide the "no T3 models found" warning on Rex-only Macs where T3 Code isn't installed.
    static func showsMissingT3ModelsWarning(providersEmpty: Bool, t3Installed: Bool, rexEnabled: Bool) -> Bool {
        providersEmpty && (t3Installed || !rexEnabled)
    }

    var body: some View {
        SettingsCard(
            section: .models,
            footer: "For threads Clawban starts from now on; running threads keep their model. Automatic uses the T3 "
                + "project's default model, then the model last used in that project. A board can have its own models "
                + "in Board Settings."
        ) {
            SettingsLabeledRow(label: "Default") {
                T3ModelPicker(title: "Default", unset: "Automatic", providers: providers, selection: Binding(
                    get: { provider.isEmpty || model.isEmpty ? nil : T3ModelChoice(provider: provider, model: model) },
                    set: { provider = $0?.provider ?? ""; model = $0?.model ?? "" }))
                .labelsHidden()
                .frame(maxWidth: 240)
            }
            rolePicker(.mate, $mate)
            rolePicker(.minion, $minion)
            rolePicker(.agent, $agent)
            if Self.showsMissingT3ModelsWarning(providersEmpty: providers.isEmpty,
                                                t3Installed: T3Client.isInstalled,
                                                rexEnabled: rexEnabled) {
                Text("Couldn't find any models in T3 Code. Open T3 Code and enable a provider there.")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.amberText)
            }
        }
        .onAppear { providers = T3Client.isInstalled ? T3Models.load() : [] }
    }

    private func rolePicker(_ role: T3ThreadRole, _ value: Binding<String>) -> some View {
        SettingsLabeledRow(label: role.label) {
            T3ModelPicker(title: role.label, unset: "Same as default", providers: providers, selection: Binding(
                get: { T3ModelChoice(stored: value.wrappedValue) },
                set: { value.wrappedValue = $0?.stored ?? "" }))
            .labelsHidden()
            .frame(maxWidth: 240)
        }
    }
}

/// Compact model and thinking-level controls shown in the chat composer footer.
/// For T3 threads, shows the active model and (when supported by that model) its thinking/reasoning level as clickable
/// menus that update the thread through T3's server. For Rex panes, shows a quiet read-only CLI/model badge.
struct ChatModelControls: View {
    var chat: MateChat
    var providers: [T3Provider]
    @State private var modelHovered = false
    @State private var thinkingHovered = false

    var body: some View {
        if chat.runtime == .rex {
            rexBadge
        } else if let selection = chat.modelSelection {
            let currentModel = T3Models.model(for: selection.choice, in: providers)
            let displayName = currentModel?.name ?? selection.model
            let providerLabel = providers.first(where: { $0.id == selection.provider })
                .map { T3Models.label(of: $0, in: providers) } ?? selection.provider
            HStack(spacing: 4) {
                modelControl(selection: selection, displayName: displayName, providerLabel: providerLabel)
                if let currentModel, let descriptor = T3Models.reasoningDescriptor(for: currentModel) {
                    thinkingControl(selection: selection, descriptor: descriptor)
                }
            }
        }
    }

    @ViewBuilder
    private var rexBadge: some View {
        if let cli = chat.rexCLI {
            let model = chat.rexModel?.trimmingCharacters(in: .whitespacesAndNewlines)
            let text = (model?.isEmpty == false) ? "\(cli.displayName) · \(model!)" : cli.displayName
            Text(text)
                .dsFont(.mono)
                .foregroundStyle(Theme.textFaint)
                .lineLimit(1)
                .truncationMode(.tail)
                .padding(.horizontal, 6)
                .padding(.vertical, 3)
                .help("Running in Rex (change model inside Rex)")
                .accessibilityLabel("Model")
                .accessibilityValue(text)
        }
    }

    @ViewBuilder
    private func modelControl(selection: T3ThreadModelSelection, displayName: String, providerLabel: String) -> some View {
        let visibleProviders = providers.compactMap { p -> (T3Provider, [T3Provider.Model])? in
            let shown = p.models.filter { !$0.hidden || selection.choice == T3ModelChoice(provider: p.id, model: $0.slug) }
            return shown.isEmpty ? nil : (p, shown)
        }
        if visibleProviders.isEmpty {
            Text(displayName)
                .dsFont(.mono)
                .foregroundStyle(Theme.textDim)
                .lineLimit(1)
                .truncationMode(.tail)
                .padding(.horizontal, 6)
                .padding(.vertical, 3)
                .help("\(displayName) · \(providerLabel)")
                .accessibilityLabel("Model")
                .accessibilityValue(displayName)
        } else {
            let currentListed = T3Models.model(for: selection.choice, in: providers) != nil
            Menu {
                if !currentListed {
                    Button {} label: {
                        Label("\(selection.model) · \(providerLabel)", systemImage: "checkmark")
                    }
                    .disabled(true)
                    Divider()
                }
                ForEach(visibleProviders, id: \.0.id) { provider, models in
                    if visibleProviders.count > 1 {
                        Section(T3Models.label(of: provider, in: providers)) {
                            modelMenuItems(provider: provider, models: models, selection: selection)
                        }
                    } else {
                        modelMenuItems(provider: provider, models: models, selection: selection)
                    }
                }
            } label: {
                HStack(spacing: 4) {
                    if chat.isUpdatingModel {
                        Spinner(color: Theme.textDim, size: 9)
                    }
                    Text(displayName)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    MenuChevron()
                }
                .dsFont(.mono)
                .foregroundStyle(modelHovered ? Theme.text : Theme.textDim)
                .padding(.horizontal, 6)
                .padding(.vertical, 3)
                .background(Theme.ink.opacity(modelHovered ? 0.08 : 0.0), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                .overlay(
                    RoundedRectangle(cornerRadius: DS.Radius.sm)
                        .strokeBorder(modelHovered ? Theme.hairline : .clear, lineWidth: 1)
                )
                .contentShape(RoundedRectangle(cornerRadius: DS.Radius.sm))
            }
            .menuStyle(.button)
            .buttonStyle(.plain)
            .menuIndicator(.hidden)
            .disabled(chat.isUpdatingModel)
            .onHover { modelHovered = $0 }
            .help("\(displayName) · \(providerLabel) — click to change model")
            .accessibilityLabel("Model")
            .accessibilityValue(displayName)
        }
    }

    @ViewBuilder
    private func modelMenuItems(provider: T3Provider, models: [T3Provider.Model], selection: T3ThreadModelSelection) -> some View {
        ForEach(models) { model in
            let choice = T3ModelChoice(provider: provider.id, model: model.slug)
            let isSelected = selection.choice == choice
            Button {
                let next = T3Models.switchingModel(from: selection, to: choice, in: providers)
                Task { await chat.setModelSelection(next) }
            } label: {
                if isSelected {
                    Label(model.name, systemImage: "checkmark")
                } else {
                    Text(model.name)
                }
            }
        }
    }

    private func thinkingControl(selection: T3ThreadModelSelection, descriptor: T3ModelOptionDescriptor) -> some View {
        let activeValue = T3Models.effectiveOptionValue(for: descriptor, selection: selection, reported: chat.reportedModelSelection)
        let labelText = T3Models.reasoningLabel(for: descriptor, value: activeValue)
        return Menu {
            Section(descriptor.label) {
                switch descriptor.kind {
                case .select:
                    ForEach(descriptor.selectableOptions) { opt in
                        let isSelected = activeValue == .string(opt.id)
                        Button {
                            let next = T3Models.settingOption(descriptor.id, value: .string(opt.id), on: selection)
                            Task { await chat.setModelSelection(next) }
                        } label: {
                            if isSelected {
                                Label(opt.label, systemImage: "checkmark")
                            } else {
                                Text(opt.label)
                            }
                        }
                    }
                case .boolean:
                    let isOn = activeValue == .bool(true)
                    Button {
                        let next = T3Models.settingOption(descriptor.id, value: .bool(true), on: selection)
                        Task { await chat.setModelSelection(next) }
                    } label: {
                        if isOn { Label("On", systemImage: "checkmark") } else { Text("On") }
                    }
                    Button {
                        let next = T3Models.settingOption(descriptor.id, value: .bool(false), on: selection)
                        Task { await chat.setModelSelection(next) }
                    } label: {
                        if !isOn { Label("Off", systemImage: "checkmark") } else { Text("Off") }
                    }
                }
            }
        } label: {
            HStack(spacing: 4) {
                Image(systemName: "brain")
                    .dsFont(.micro)
                Text(labelText)
                    .lineLimit(1)
                MenuChevron()
            }
            .dsFont(.mono)
            .foregroundStyle(thinkingHovered ? Theme.text : Theme.textDim)
            .padding(.horizontal, 6)
            .padding(.vertical, 3)
            .background(Theme.ink.opacity(thinkingHovered ? 0.08 : 0.0), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
            .overlay(
                RoundedRectangle(cornerRadius: DS.Radius.sm)
                    .strokeBorder(thinkingHovered ? Theme.hairline : .clear, lineWidth: 1)
            )
            .contentShape(RoundedRectangle(cornerRadius: DS.Radius.sm))
            .fixedSize()
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .disabled(chat.isUpdatingModel)
        .onHover { thinkingHovered = $0 }
        .help("\(descriptor.label): \(labelText) — click to change")
        .accessibilityLabel(descriptor.label)
        .accessibilityValue(labelText)
    }
}

/// Model and thinking-level controls for starting a new T3 session (used by `QuickTaskSheet` and `CardDetailView`).
/// Shows the resolved default model when `isOverridden` is false, lets the user pick any cached T3 model grouped by
/// provider, and exposes the selected model's reasoning/thinking option when it supports one.
struct T3SessionModelControls: View {
    var selection: T3ThreadModelSelection?
    var defaultSelection: T3ThreadModelSelection?
    var providers: [T3Provider]
    var isOverridden: Bool
    var compact: Bool = false
    var onSelect: (T3ThreadModelSelection) -> Void
    var onResetToDefault: () -> Void
    @State private var modelHovered = false
    @State private var thinkingHovered = false

    private var visibleProviders: [(T3Provider, [T3Provider.Model])] {
        providers.compactMap { p in
            let shown = p.models.filter { !$0.hidden || selection?.choice == T3ModelChoice(provider: p.id, model: $0.slug) }
            return shown.isEmpty ? nil : (p, shown)
        }
    }

    var body: some View {
        let currentModel = selection.flatMap { T3Models.model(for: $0.choice, in: providers) }
        HStack(spacing: 6) {
            modelControl(currentModel: currentModel)
            if let selection, let currentModel, let descriptor = T3Models.reasoningDescriptor(for: currentModel) {
                thinkingControl(selection: selection, descriptor: descriptor)
            }
        }
    }

    @ViewBuilder
    private func modelControl(currentModel: T3Provider.Model?) -> some View {
        let displayName = currentModel?.name ?? selection?.model ?? "Automatic"
        let providerLabel = selection.map { sel in
            providers.first(where: { $0.id == sel.provider }).map { T3Models.label(of: $0, in: providers) } ?? sel.provider
        }
        let showProviderInline = !compact && visibleProviders.count > 1 && providerLabel != nil
        let helpText: String = {
            let base = providerLabel.map { "\(displayName) · \($0)" } ?? displayName
            return isOverridden ? "\(base) (for this session) — click to change model"
                                : "\(base) (default) — click to change model"
        }()

        if visibleProviders.isEmpty {
            Text(displayName)
                .dsFont(.meta, weight: .semibold)
                .foregroundStyle(Theme.textDim)
                .lineLimit(1)
                .truncationMode(.tail)
                .padding(.horizontal, 8)
                .padding(.vertical, 5)
                .background(Theme.ink.opacity(0.04), in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
                .help(helpText)
                .accessibilityLabel("T3 model")
                .accessibilityValue(displayName)
        } else {
            let currentListed = selection == nil || currentModel != nil
            Menu {
                if isOverridden {
                    if let def = defaultSelection {
                        let defName = T3Models.name(of: def.choice, in: providers) ?? def.model
                        Button("Use default (\(defName))", action: onResetToDefault)
                    } else {
                        Button("Use default", action: onResetToDefault)
                    }
                    Divider()
                }
                if let selection, !currentListed, let providerLabel {
                    Button {} label: {
                        Label("\(selection.model) · \(providerLabel)", systemImage: "checkmark")
                    }
                    .disabled(true)
                    Divider()
                }
                ForEach(visibleProviders, id: \.0.id) { provider, models in
                    if visibleProviders.count > 1 {
                        Section(T3Models.label(of: provider, in: providers)) {
                            modelMenuItems(provider: provider, models: models)
                        }
                    } else {
                        modelMenuItems(provider: provider, models: models)
                    }
                }
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: "cpu")
                        .dsFont(.micro)
                        .foregroundStyle(Theme.textDim)
                    Text(displayName)
                        .foregroundStyle(selection == nil ? Theme.textDim : Theme.text)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    if showProviderInline, let providerLabel {
                        Text("· \(providerLabel)")
                            .foregroundStyle(Theme.textFaint)
                            .lineLimit(1)
                            .truncationMode(.tail)
                    }
                    MenuChevron()
                }
                .dsFont(.meta, weight: .semibold)
                .padding(.horizontal, 8)
                .padding(.vertical, 5)
                .background(Theme.ink.opacity(modelHovered ? 0.08 : 0.04), in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
                .contentShape(RoundedRectangle(cornerRadius: DS.Radius.md))
            }
            .menuStyle(.button)
            .buttonStyle(.plain)
            .menuIndicator(.hidden)
            .onHover { modelHovered = $0 }
            .help(helpText)
            .accessibilityLabel("T3 model")
            .accessibilityValue(displayName)
        }
    }

    @ViewBuilder
    private func modelMenuItems(provider: T3Provider, models: [T3Provider.Model]) -> some View {
        ForEach(models) { model in
            let choice = T3ModelChoice(provider: provider.id, model: model.slug)
            let isSelected = selection?.choice == choice
            Button {
                let next = T3Models.switchingModel(from: selection, to: choice, in: providers)
                onSelect(next)
            } label: {
                if isSelected {
                    Label(model.name, systemImage: "checkmark")
                } else {
                    Text(model.name)
                }
            }
        }
    }

    private func thinkingControl(selection: T3ThreadModelSelection, descriptor: T3ModelOptionDescriptor) -> some View {
        let activeValue = T3Models.effectiveOptionValue(for: descriptor, selection: selection)
        let labelText = T3Models.reasoningLabel(for: descriptor, value: activeValue)
        return Menu {
            Section(descriptor.label) {
                switch descriptor.kind {
                case .select:
                    ForEach(descriptor.selectableOptions) { opt in
                        let isSelected = activeValue == .string(opt.id)
                        Button {
                            onSelect(T3Models.settingOption(descriptor.id, value: .string(opt.id), on: selection))
                        } label: {
                            if isSelected {
                                Label(opt.label, systemImage: "checkmark")
                            } else {
                                Text(opt.label)
                            }
                        }
                    }
                case .boolean:
                    let isOn = activeValue == .bool(true)
                    Button {
                        onSelect(T3Models.settingOption(descriptor.id, value: .bool(true), on: selection))
                    } label: {
                        if isOn { Label("On", systemImage: "checkmark") } else { Text("On") }
                    }
                    Button {
                        onSelect(T3Models.settingOption(descriptor.id, value: .bool(false), on: selection))
                    } label: {
                        if !isOn { Label("Off", systemImage: "checkmark") } else { Text("Off") }
                    }
                }
            }
        } label: {
            HStack(spacing: 4) {
                Image(systemName: "brain")
                    .dsFont(.micro)
                    .foregroundStyle(Theme.textDim)
                Text(labelText)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                MenuChevron()
            }
            .dsFont(.meta, weight: .semibold)
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .background(Theme.ink.opacity(thinkingHovered ? 0.08 : 0.04), in: RoundedRectangle(cornerRadius: DS.Radius.md))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
            .contentShape(RoundedRectangle(cornerRadius: DS.Radius.md))
            .fixedSize()
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .onHover { thinkingHovered = $0 }
        .help("\(descriptor.label): \(labelText) — click to change")
        .accessibilityLabel(descriptor.label)
        .accessibilityValue(labelText)
    }
}
