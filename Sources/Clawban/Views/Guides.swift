import SwiftUI

/// The title and one-line explanation at the top of every sheet, so a form says what it's for before asking anything.
struct SheetHeader: View {
    var title: String
    var systemImage: String
    var subtitle: String

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Label(title, systemImage: systemImage)
                .dsFont(.title)
                .foregroundStyle(Theme.text)
            Text(subtitle)
                .dsFont(.body)
                .foregroundStyle(Theme.textDim)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}
