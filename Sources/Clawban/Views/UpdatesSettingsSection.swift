import SwiftUI

/// Settings → Updates: the version, whether Clawban checks GitHub releases by itself, the beta opt-in, a button to
/// check now, and "Restart to Update" when a downloaded update is waiting.
struct UpdatesSettingsSection: View {
    @State private var updates = UpdateController.shared

    var body: some View {
        Section {
            LabeledContent("Version", value: updates.versionLabel)
            if updates.enabled {
                Toggle("Check for updates automatically", isOn: Binding(get: { updates.automaticChecks },
                                                                        set: { updates.automaticChecks = $0 }))
                Toggle("Beta updates", isOn: Binding(get: { updates.betaUpdates }, set: { updates.betaUpdates = $0 }))
                Text(updates.betaUpdates
                     ? "You get every build as soon as it's merged. Turning this off keeps this build until a release passes it."
                     : "You get releases. Turn on to get every build as soon as it's merged, before it's released.")
                    .uiFont(.caption).foregroundStyle(.secondary)
                Button("Check for Updates…") { updates.checkForUpdates() }.disabled(!updates.enabled)
                if let version = updates.waitingVersion {
                    LabeledContent("Clawban \(version) is downloaded") {
                        Button("Restart to Update") { updates.installWaitingUpdate() }
                    }
                    Text("It installs by itself after 10 minutes without keyboard or mouse input, or when you quit.")
                        .uiFont(.caption).foregroundStyle(.secondary)
                }
                if !updates.canCheck {
                    Text("An update check is in progress. If it gets stuck, Clawban resets it after 15 minutes.")
                        .uiFont(.caption).foregroundStyle(.secondary)
                }
            } else {
                Text("This is a local build, so it doesn't update itself. Releases published from GitHub do.")
                    .uiFont(.caption).foregroundStyle(.secondary)
            }
        } header: {
            SettingsHeader(.updates)
        }
    }
}
