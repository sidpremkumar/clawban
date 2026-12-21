import SwiftUI

/// Settings → Updates: the version, whether Clawban checks GitHub releases by itself, the beta opt-in, a button to
/// check now, and "Restart to Update" when a downloaded update is waiting.
struct UpdatesSettingsSection: View {
    @State private var updates = UpdateController.shared

    var body: some View {
        SettingsCard(section: .updates) {
            SettingsLabeledRow(label: "Version") {
                MonoBadge(text: updates.versionLabel)
            }
            if updates.enabled {
                SettingsCardDivider()
                Toggle("Check for updates automatically", isOn: Binding(get: { updates.automaticChecks },
                                                                        set: { updates.automaticChecks = $0 }))
                    .dsFont(.body)
                Toggle("Beta updates", isOn: Binding(get: { updates.betaUpdates }, set: { updates.betaUpdates = $0 }))
                    .dsFont(.body)
                Text(updates.betaUpdates
                     ? "You get every build as soon as it's merged. Turning this off keeps this build until a release passes it."
                     : "You get releases. Turn on to get every build as soon as it's merged, before it's released.")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                HStack(spacing: 8) {
                    Button("Check for Updates…") { updates.checkForUpdates() }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .disabled(!updates.enabled)
                    if let version = updates.waitingVersion {
                        Spacer()
                        Text("Clawban \(version) ready")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.green)
                        Button("Restart to Update") { updates.installWaitingUpdate() }
                            .buttonStyle(ActionButtonStyle(tier: .primary))
                    }
                }
                if updates.waitingVersion != nil {
                    Text("It installs by itself after 10 minutes without keyboard or mouse input, or when you quit.")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                }
                if !updates.canCheck {
                    Text("An update check is in progress. If it gets stuck, Clawban resets it after 15 minutes.")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                }
            } else {
                Text("This is a local build, so it doesn't update itself. Releases published from GitHub do.")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
            }
        }
    }
}
