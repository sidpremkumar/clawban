import Foundation

/// A provider instance id plus model slug, always passed to `t3 thread start` together.
struct T3ModelChoice: Hashable, Codable, Sendable {
    var provider: String
    var model: String
}

/// Stored in UserDefaults as `provider/model`. Split at the first slash: slugs can contain one, instance ids can't.
extension T3ModelChoice {
    init?(stored: String?) {
        guard let parts = stored?.split(separator: "/", maxSplits: 1), parts.count == 2 else { return nil }
        self.init(provider: String(parts[0]), model: String(parts[1]))
    }

    var stored: String { "\(provider)/\(model)" }
}

/// What a thread Clawban starts is for. Each can have its own model.
enum T3ThreadRole: String, CaseIterable, Identifiable, Sendable {
    case mate, minion, agent

    var id: String { rawValue }
    var label: String {
        switch self {
        case .mate: "Captains"
        case .minion: "Minions"
        case .agent: "Card agents"
        }
    }
    /// UserDefaults key of this role's model (`T3ModelChoice.stored`); empty or missing uses the default model.
    var defaultsKey: String { "t3Model.\(rawValue)" }
}

/// A board's own models; a nil one follows Settings.
struct BoardModels: Codable, Hashable {
    var mate: T3ModelChoice?
    var minion: T3ModelChoice?
    var agent: T3ModelChoice?

    var isEmpty: Bool { mate == nil && minion == nil && agent == nil }

    subscript(role: T3ThreadRole) -> T3ModelChoice? {
        get {
            switch role {
            case .mate: mate
            case .minion: minion
            case .agent: agent
            }
        }
        set {
            switch role {
            case .mate: mate = newValue
            case .minion: minion = newValue
            case .agent: agent = newValue
            }
        }
    }
}

/// One selectable value of a provider model option (e.g. "Low", "Medium", "High").
struct T3ModelOptionChoice: Equatable, Hashable, Identifiable, Sendable {
    var id: String
    var label: String
    var description: String? = nil
    var isDefault = false
}

/// The value stored in a thread's `modelSelection.options` entry (select id or boolean toggle).
enum T3ModelOptionValue: Equatable, Hashable, Sendable {
    case string(String)
    case bool(Bool)

    var jsonValue: Any {
        switch self {
        case .string(let s): s
        case .bool(let b): b
        }
    }

    /// Value formatted for `t3 thread start --option id=value`.
    var cliValue: String {
        switch self {
        case .string(let s): s
        case .bool(let b): b ? "true" : "false"
        }
    }

    static func parse(_ raw: Any?) -> T3ModelOptionValue? {
        if let s = raw as? String {
            let trimmed = s.trimmingCharacters(in: .whitespacesAndNewlines)
            return trimmed.isEmpty ? nil : .string(trimmed)
        }
        if let n = raw as? NSNumber, CFGetTypeID(n) == CFBooleanGetTypeID() {
            return .bool(n.boolValue)
        }
        return nil
    }
}

/// One option selection on a T3 thread's `modelSelection.options`.
struct T3ModelOptionSelection: Equatable, Hashable, Sendable {
    var id: String
    var value: T3ModelOptionValue
}

/// A configurable option on a T3 model, parsed from `capabilities.optionDescriptors` in `~/.t3/caches/<instance>.json`.
struct T3ModelOptionDescriptor: Equatable, Hashable, Identifiable, Sendable {
    enum Kind: String, Equatable, Hashable, Sendable {
        case select
        case boolean
    }

    var id: String
    var label: String
    var kind: Kind
    var role: String? = nil
    var options: [T3ModelOptionChoice] = []
    var currentValue: T3ModelOptionValue? = nil
    /// Option ids applied via prompt prefix (e.g. `ultrathink`), excluded from the persistent option picker.
    var promptInjectedValues: [String] = []

    var selectableOptions: [T3ModelOptionChoice] {
        guard !promptInjectedValues.isEmpty else { return options }
        let excluded = Set(promptInjectedValues)
        return options.filter { !excluded.contains($0.id) }
    }
}

/// A thread's active model and option selections in T3 (`modelSelection`).
struct T3ThreadModelSelection: Equatable, Hashable, Sendable {
    var provider: String
    var model: String
    var options: [T3ModelOptionSelection] = []

    var choice: T3ModelChoice { T3ModelChoice(provider: provider, model: model) }

    func optionValue(for id: String) -> T3ModelOptionValue? {
        options.first { $0.id == id }?.value
    }
}

/// A provider set up in T3 Code and the models it offers.
struct T3Provider: Equatable, Identifiable, Sendable {
    struct Model: Equatable, Identifiable, Sendable {
        var slug: String
        var name: String
        var aliases: [String] = []
        /// Hidden from T3's model picker by the user: left out of Clawban's too, but still usable by name.
        var hidden = false
        var optionDescriptors: [T3ModelOptionDescriptor] = []
        var id: String { slug }
    }

    var id: String
    var name: String
    var models: [Model]
}

/// The models T3 Code offers. T3's CLI can't list them, so this reads (only) the provider snapshots T3 keeps in
/// `~/.t3/caches/<instance>.json`, and the models hidden in T3's settings.
enum T3Models {
    /// Known select option ids for thinking/reasoning level, in the same priority order T3's UI uses.
    static let reasoningOptionIDs = [
        "reasoningEffort", "effort", "reasoning", "variant", "reasoning_effort", "thinking_level", "thought_level",
    ]

    private static var t3Home: URL {
        FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".t3")
    }

    /// The enabled providers that have models, by name. Empty when T3's files can't be read.
    static func load(caches: URL = t3Home.appendingPathComponent("caches"),
                     settings: URL = t3Home.appendingPathComponent("userdata/settings.json")) -> [T3Provider] {
        let hidden = hiddenModels(settingsJSON: try? Data(contentsOf: settings))
        let files = (try? FileManager.default.contentsOfDirectory(at: caches, includingPropertiesForKeys: nil)) ?? []
        return files.filter { $0.pathExtension == "json" }
            .compactMap { (try? Data(contentsOf: $0)).flatMap { provider(snapshotJSON: $0, hidden: hidden) } }
            .sorted { ($0.name.lowercased(), $0.id) < ($1.name.lowercased(), $1.id) }
    }

    /// One provider snapshot, or nil when it's disabled, has no models, or the file is something else.
    static func provider(snapshotJSON data: Data, hidden: [String: Set<String>] = [:]) -> T3Provider? {
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let id = obj["instanceId"] as? String, !id.isEmpty, obj["enabled"] as? Bool == true else { return nil }
        let models = (obj["models"] as? [[String: Any]] ?? []).compactMap { m -> T3Provider.Model? in
            guard let slug = m["slug"] as? String, !slug.isEmpty else { return nil }
            let descriptors = parseOptionDescriptors((m["capabilities"] as? [String: Any])?["optionDescriptors"])
            return T3Provider.Model(slug: slug, name: m["name"] as? String ?? slug, aliases: m["aliases"] as? [String] ?? [],
                                    hidden: hidden[id]?.contains(slug) == true, optionDescriptors: descriptors)
        }
        return models.isEmpty ? nil : T3Provider(id: id, name: obj["displayName"] as? String ?? id, models: models)
    }

    static func parseOptionDescriptors(_ raw: Any?) -> [T3ModelOptionDescriptor] {
        guard let list = raw as? [[String: Any]] else { return [] }
        return list.compactMap { item in
            guard let id = (item["id"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !id.isEmpty,
                  let kindRaw = item["type"] as? String, let kind = T3ModelOptionDescriptor.Kind(rawValue: kindRaw) else {
                return nil
            }
            let label = (item["label"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
            let role = item["role"] as? String
            let currentValue = T3ModelOptionValue.parse(item["currentValue"])
            let promptInjected = item["promptInjectedValues"] as? [String] ?? []
            let options: [T3ModelOptionChoice] = (item["options"] as? [[String: Any]] ?? []).compactMap { opt in
                guard let optID = (opt["id"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !optID.isEmpty else {
                    return nil
                }
                let optLabel = (opt["label"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
                return T3ModelOptionChoice(
                    id: optID,
                    label: optLabel?.isEmpty == false ? optLabel! : optID,
                    description: opt["description"] as? String,
                    isDefault: opt["isDefault"] as? Bool == true
                )
            }
            return T3ModelOptionDescriptor(
                id: id,
                label: label?.isEmpty == false ? label! : id,
                kind: kind,
                role: role,
                options: options,
                currentValue: currentValue,
                promptInjectedValues: promptInjected
            )
        }
    }

    /// Parses a T3 `modelSelection` object (with optional `options` array or legacy object).
    static func parseThreadModelSelection(_ obj: [String: Any]?) -> T3ThreadModelSelection? {
        guard let obj else { return nil }
        let provider = (obj["instanceId"] as? String) ?? (obj["providerInstanceId"] as? String) ?? (obj["provider"] as? String)
        guard let provider, !provider.isEmpty, let model = obj["model"] as? String, !model.isEmpty else { return nil }
        let options = parseOptionSelections(obj["options"])
        return T3ThreadModelSelection(provider: provider, model: model, options: options)
    }

    static func parseThreadModelSelection(json: String?) -> T3ThreadModelSelection? {
        guard let json, let data = json.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
        return parseThreadModelSelection(obj)
    }

    static func parseOptionSelections(_ raw: Any?) -> [T3ModelOptionSelection] {
        if let arr = raw as? [[String: Any]] {
            return arr.compactMap { entry in
                guard let id = (entry["id"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !id.isEmpty,
                      let value = T3ModelOptionValue.parse(entry["value"]) else { return nil }
                return T3ModelOptionSelection(id: id, value: value)
            }
        }
        if let dict = raw as? [String: Any] {
            return dict.keys.sorted().compactMap { key in
                let id = key.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !id.isEmpty, let value = T3ModelOptionValue.parse(dict[key]) else { return nil }
                return T3ModelOptionSelection(id: id, value: value)
            }
        }
        return []
    }

    /// Instance id → the slugs the user hid in T3's model picker.
    static func hiddenModels(settingsJSON data: Data?) -> [String: Set<String>] {
        guard let data, let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let prefs = obj["providerModelPreferences"] as? [String: Any] else { return [:] }
        return prefs.compactMapValues { ($0 as? [String: Any])?["hiddenModels"] as? [String] }.mapValues(Set.init)
    }

    /// The provider's model entry for `choice`, or nil when T3 doesn't offer it.
    static func model(for choice: T3ModelChoice, in providers: [T3Provider]) -> T3Provider.Model? {
        providers.first { $0.id == choice.provider }?.models.first { $0.slug == choice.model }
    }

    /// "Claude Opus 5.5", or nil when T3 doesn't offer the model (any more).
    static func name(of choice: T3ModelChoice, in providers: [T3Provider]) -> String? {
        model(for: choice, in: providers)?.name
    }

    /// The primary thinking/reasoning option descriptor for `model`, if it exposes one.
    static func reasoningDescriptor(for model: T3Provider.Model) -> T3ModelOptionDescriptor? {
        let selects = model.optionDescriptors.filter { $0.kind == .select && !$0.selectableOptions.isEmpty }
        if let byRole = selects.first(where: { $0.role == "reasoning" }) {
            return byRole
        }
        for id in reasoningOptionIDs {
            if let match = selects.first(where: { $0.id == id }) {
                return match
            }
        }
        return model.optionDescriptors.first { $0.kind == .boolean && $0.id == "thinking" }
    }

    /// The active value for `descriptor`, combining the thread's explicit selection, provider-reported metadata,
    /// and the descriptor's cached default.
    static func effectiveOptionValue(
        for descriptor: T3ModelOptionDescriptor,
        selection: T3ThreadModelSelection?,
        reported: T3ThreadModelSelection? = nil
    ) -> T3ModelOptionValue? {
        let reportedMatches = selection != nil && reported != nil
            && selection?.provider == reported?.provider
            && selection?.model == reported?.model
        let raw = selection?.optionValue(for: descriptor.id)
            ?? (reportedMatches ? reported?.optionValue(for: descriptor.id) : nil)
            ?? descriptor.currentValue
        switch descriptor.kind {
        case .select:
            let choices = descriptor.selectableOptions
            let fallback: T3ModelOptionValue? = {
                if case .string(let cur) = descriptor.currentValue, choices.contains(where: { $0.id == cur }) {
                    return .string(cur)
                }
                return choices.first(where: \.isDefault).map { .string($0.id) }
            }()
            if case .string(let id) = raw {
                if descriptor.promptInjectedValues.contains(id) {
                    return choices.first(where: \.isDefault).map { .string($0.id) } ?? fallback
                }
                if choices.contains(where: { $0.id == id }) {
                    return .string(id)
                }
                if descriptor.id == "effort", id == "ultracode", choices.contains(where: { $0.id == "xhigh" }) {
                    return .string("xhigh")
                }
            }
            return fallback
        case .boolean:
            if case .bool(let b) = raw { return .bool(b) }
            if case .bool(let b) = descriptor.currentValue { return .bool(b) }
            return .bool(false)
        }
    }

    /// Short display label for the reasoning/thinking pill in the chat composer.
    static func reasoningLabel(for descriptor: T3ModelOptionDescriptor, value: T3ModelOptionValue?) -> String {
        switch descriptor.kind {
        case .select:
            if case .string(let id) = value,
               let choice = descriptor.selectableOptions.first(where: { $0.id == id }) {
                return choice.label
            }
            if case .string(let id) = value { return id }
            return descriptor.label
        case .boolean:
            return value == .bool(true) ? "Thinking" : "No thinking"
        }
    }

    /// Builds a new `T3ThreadModelSelection` when switching to `choice`, keeping only options that stay valid on the target model.
    static func switchingModel(
        from current: T3ThreadModelSelection?,
        to choice: T3ModelChoice,
        in providers: [T3Provider]
    ) -> T3ThreadModelSelection {
        if let current, current.choice == choice { return current }
        guard let current, let target = model(for: choice, in: providers) else {
            return T3ThreadModelSelection(provider: choice.provider, model: choice.model)
        }
        let descriptorsByID = Dictionary(uniqueKeysWithValues: target.optionDescriptors.map { ($0.id, $0) })
        let preserved = current.options.filter { opt in
            guard let desc = descriptorsByID[opt.id] else { return false }
            switch (desc.kind, opt.value) {
            case (.select, .string(let id)):
                return desc.selectableOptions.contains { $0.id == id }
            case (.boolean, .bool):
                return true
            default:
                return false
            }
        }
        return T3ThreadModelSelection(provider: choice.provider, model: choice.model, options: preserved)
    }

    /// Returns `current` with option `id` set to `value`, leaving all other options untouched.
    static func settingOption(_ id: String, value: T3ModelOptionValue, on current: T3ThreadModelSelection) -> T3ThreadModelSelection {
        var copy = current
        if let i = copy.options.firstIndex(where: { $0.id == id }) {
            copy.options[i].value = value
        } else {
            copy.options.append(T3ModelOptionSelection(id: id, value: value))
        }
        return copy
    }

    /// Static providers for `-demo` mode when T3 isn't installed or has no cached providers.
    static let demoProviders: [T3Provider] = [
        T3Provider(id: "claudeAgent", name: "Claude", models: [
            T3Provider.Model(slug: "claude-opus-5-5", name: "Claude Opus 5.5", optionDescriptors: [
                T3ModelOptionDescriptor(id: "effort", label: "Reasoning", kind: .select, options: [
                    .init(id: "low", label: "Low"),
                    .init(id: "medium", label: "Medium", isDefault: true),
                    .init(id: "high", label: "High"),
                    .init(id: "max", label: "Max"),
                ]),
            ]),
            T3Provider.Model(slug: "claude-sonnet-5-5", name: "Claude Sonnet 5.5", optionDescriptors: [
                T3ModelOptionDescriptor(id: "effort", label: "Reasoning", kind: .select, options: [
                    .init(id: "low", label: "Low"),
                    .init(id: "medium", label: "Medium"),
                    .init(id: "high", label: "High", isDefault: true),
                ]),
            ]),
        ]),
    ]

    /// The provider's name, with its instance id when another provider has the same name.
    static func label(of provider: T3Provider, in providers: [T3Provider]) -> String {
        providers.filter { $0.name == provider.name }.count > 1 ? "\(provider.name) (\(provider.id))" : provider.name
    }

    /// Finds the model an agent asked for by slug, name or alias, optionally narrowed to a provider (id or name,
    /// also as `provider/model`). Throws with the available models when there's no match or more than one.
    static func resolve(model: String, provider: String?, in providers: [T3Provider]) throws -> T3ModelChoice {
        var model = model, provider = provider
        func same(_ a: String, _ b: String) -> Bool { a.caseInsensitiveCompare(b) == .orderedSame }
        if provider == nil, let q = T3ModelChoice(stored: model),
           providers.isEmpty || providers.contains(where: { same($0.id, q.provider) }) {
            (provider, model) = (q.provider, q.model)
        }
        if providers.isEmpty {
            guard let provider else {
                throw T3Error(message: "Couldn't read T3 Code's models, so pass `provider` (T3's provider instance id) with the model's exact id.")
            }
            return T3ModelChoice(provider: provider, model: model)
        }
        let matches = providers
            .filter { p in provider.map { same(p.id, $0) || same(p.name, $0) } ?? true }
            .compactMap { p in
                (p.models.first { same($0.slug, model) }
                    ?? p.models.first { m in same(m.name, model) || m.aliases.contains { same($0, model) } })
                    .map { T3ModelChoice(provider: p.id, model: $0.slug) }
            }
        if matches.count == 1 { return matches[0] }
        if matches.count > 1 {
            throw T3Error(message: "Several providers offer \"\(model)\": pass `provider` as one of "
                          + matches.map(\.provider).joined(separator: ", ") + ".")
        }
        let available = providers.compactMap { p -> String? in
            let shown = p.models.filter { !$0.hidden }.map(\.slug)
            return shown.isEmpty ? nil : "\(p.id): \(shown.joined(separator: ", "))"
        }
        throw T3Error(message: "T3 Code has no model \"\(model)\"" + (provider.map { " from provider \"\($0)\"" } ?? "")
                      + ". Available: " + available.joined(separator: "; ") + ".")
    }
}
