import SwiftUI

/// Settings → Grafana: the URL and a service-account token that canvases query (see `GrafanaClient`).
/// The token is saved by `Secrets` (a file only this user can read); it is never shown again, and never reaches a canvas page or the captain.
struct GrafanaSettingsSection: View {
    @AppStorage(GrafanaClient.urlKey) private var url = ""
    @State private var tokenDraft = ""
    @State private var hasToken = false
    @State private var checking = false
    @State private var result: String?
    @State private var ok = false
    @FocusState private var focusedField: Field?

    private enum Field { case url, token }

    var body: some View {
        SettingsCard(
            section: .grafana,
            footer: "A data source for the canvases the captain and mates draw: they can chart Prometheus and ClickHouse queries live. Create a "
                + "service account with the Viewer role in Grafana → Administration → Service accounts and paste its "
                + "token. It is saved on this Mac in a file only you can read; neither the captain nor the mates ever see it, they only name queries Clawban runs. "
                + "Logs and SQL databases are not queryable."
        ) {
            VStack(alignment: .leading, spacing: 4) {
                Text("URL").dsFont(.meta).foregroundStyle(Theme.textDim)
                TextField("https://grafana.example.com", text: $url)
                    .dsFont(.mono)
                    .textContentType(.URL)
                    .focused($focusedField, equals: .url)
                    .panelField(focused: focusedField == .url)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text("Service-account token").dsFont(.meta).foregroundStyle(Theme.textDim)
                SecureField(hasToken ? "Saved — type to replace" : "glsa_…", text: $tokenDraft)
                    .dsFont(.mono)
                    .focused($focusedField, equals: .token)
                    .panelField(focused: focusedField == .token)
            }
            HStack(spacing: 8) {
                Button("Save & Test") { Task { await saveAndTest() } }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .disabled(checking || GrafanaClient.normalizedURL(url) == nil || (tokenDraft.isEmpty && !hasToken))
                if hasToken {
                    Button("Remove Token") {
                        Secrets.remove(GrafanaClient.keyAccount)
                        hasToken = false
                        tokenDraft = ""
                        result = nil
                    }
                    .buttonStyle(ActionButtonStyle(tier: .secondary, tint: Theme.redText))
                }
                Spacer()
                if checking { Spinner(color: Theme.textDim, size: 11) }
            }
            if let result {
                Label(result, systemImage: ok ? "checkmark.circle.fill" : "xmark.octagon.fill")
                    .dsFont(.meta)
                    .foregroundStyle(ok ? Theme.green : Theme.redText)
            }
        }
        .onAppear { hasToken = Secrets.get(GrafanaClient.keyAccount) != nil }
    }

    private func saveAndTest() async {
        checking = true
        defer { checking = false }
        let token = tokenDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        var client = GrafanaClient(baseURL: GrafanaClient.normalizedURL(url), token: token.isEmpty ? Secrets.get(GrafanaClient.keyAccount) : token)
        client.baseURL = GrafanaClient.normalizedURL(url)
        do {
            let org = try await client.check()
            let sources = try await client.datasources()
            if !token.isEmpty { Secrets.set(token, for: GrafanaClient.keyAccount) }
            hasToken = Secrets.get(GrafanaClient.keyAccount) != nil
            tokenDraft = ""
            ok = true
            result = "Connected to \(org): \(sources.filter(\.allowed).count) queryable datasource(s)"
        } catch {
            ok = false
            result = error.localizedDescription
        }
    }
}
