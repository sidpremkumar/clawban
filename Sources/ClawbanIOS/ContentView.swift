import SwiftUI

struct ContentView: View {
    private var version: String {
        let info = Bundle.main.infoDictionary
        let short = info?["CFBundleShortVersionString"] as? String ?? "?"
        let build = info?["CFBundleVersion"] as? String ?? "?"
        return "\(short) (\(build))"
    }

    var body: some View {
        VStack(spacing: 20) {
            Image(systemName: "rectangle.split.3x1")
                .font(.system(size: 64, weight: .semibold))
                .foregroundStyle(.tint)
            Text("Clawban")
                .font(.largeTitle.bold())
            Text("Your boards, on your phone. Coming soon.")
                .font(.body)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
            Text(version)
                .font(.footnote.monospaced())
                .foregroundStyle(.tertiary)
        }
        .padding(32)
    }
}

#Preview {
    ContentView()
}
