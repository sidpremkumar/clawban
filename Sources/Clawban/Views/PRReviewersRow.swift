import SwiftUI

/// Who has been asked to review, and what each has said. A chip is a person: click for Re-request or Remove the request;
/// the plus asks someone new (anyone who can be assigned in the repo).
struct PRReviewersRow: View {
    var key: PRKey
    var detail: PRDetail
    var model: PRReviewModel
    @State private var addOpen = false

    var body: some View {
        HStack(spacing: 6) {
            Text("Reviewers").uiFont(size: 11, weight: .semibold).foregroundStyle(Theme.textFaint)
            ForEach(detail.reviewerStates) { r in chip(r) }
            if detail.reviewerStates.isEmpty { Text("none yet").uiFont(.caption).foregroundStyle(Theme.textFaint) }
            Button { addOpen = true } label: {
                Image(systemName: "plus").uiFont(size: 10, weight: .bold)
                    .frame(width: 20, height: 20).background(Circle().fill(Theme.card))
            }
            .buttonStyle(.plain).help("Ask someone to review")
            .popover(isPresented: $addOpen, arrowEdge: .bottom) {
                PRAddReviewerPopover(key: key, detail: detail, model: model) { addOpen = false }
            }
            Spacer(minLength: 0)
        }
    }

    private func chip(_ r: PRReviewerState) -> some View {
        let (symbol, tint, word) = Self.look(r.state)
        return Menu {
            Text("\(r.person.login): \(word)")
            Divider()
            if !r.isTeam {
                Button(r.isRequested ? "Ask Again" : "Re-request Review") {
                    Task { await model.requestReviewers(key, logins: [r.person.login]) }
                }
            }
            if r.isRequested && !r.isTeam {
                Button("Remove the Request", role: .destructive) { Task { await model.removeReviewer(key, login: r.person.login) } }
            }
            if !r.isTeam, let u = URL(string: "https://github.com/\(r.person.login)") {
                Button("Open Profile") { NSWorkspace.shared.open(u) }
            }
        } label: {
            HStack(spacing: 4) {
                if r.isTeam { Image(systemName: "person.2.fill").uiFont(size: 10) } else { PRAvatar(person: r.person, size: 16) }
                Text(r.person.login).uiFont(size: 11.5, weight: .medium).lineLimit(1)
                Image(systemName: symbol).uiFont(size: 10, weight: .bold).foregroundStyle(tint)
            }
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(Capsule().fill(Theme.card))
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
        .help("\(r.person.login): \(word)")
    }

    static func look(_ state: String) -> (String, Color, String) {
        switch state {
        case "APPROVED": return ("checkmark.circle.fill", Theme.green, "approved")
        case "CHANGES_REQUESTED": return ("exclamationmark.circle.fill", Theme.red, "asked for changes")
        case "COMMENTED": return ("text.bubble.fill", Theme.textDim, "commented")
        case "DISMISSED": return ("minus.circle", Theme.textFaint, "review dismissed")
        default: return ("clock.fill", Theme.amber, "asked to review")
        }
    }
}

private struct PRAddReviewerPopover: View {
    var key: PRKey
    var detail: PRDetail
    var model: PRReviewModel
    var close: () -> Void
    @State private var query = ""

    private var matches: [PRPerson] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        let asked = Set(detail.reviewerStates.filter(\.isRequested).map(\.person.login))
        let author = detail.summary.author?.login
        var list = (model.assignable[key.repo] ?? []).filter { !asked.contains($0.login) && $0.login != author }
        if !q.isEmpty { list = list.filter { $0.login.lowercased().contains(q) } }
        return Array(list.prefix(40))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Ask for a review").uiFont(size: 13, weight: .semibold)
            TextField("Search \(key.name) people, or type a GitHub login", text: $query)
                .textFieldStyle(.roundedBorder)
                .onSubmit { ask(query) }
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(matches, id: \.login) { p in
                        Button { ask(p.login) } label: {
                            HStack(spacing: 8) {
                                PRAvatar(person: p, size: 20)
                                Text(p.login).uiFont(.callout)
                                Spacer()
                            }
                            .padding(.horizontal, 6).padding(.vertical, 4).contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                    if matches.isEmpty {
                        Text(model.assignable[key.repo] == nil ? "Reading who can review…" : "No one matches. Press return to ask “\(query)” anyway.")
                            .uiFont(.caption).foregroundStyle(Theme.textFaint).padding(6)
                    }
                }
            }
            .frame(height: 200)
        }
        .padding(12).frame(width: 300)
        .task { await model.loadAssignable(key.repo) }
    }

    private func ask(_ login: String) {
        let l = login.trimmingCharacters(in: .whitespaces).trimmingCharacters(in: CharacterSet(charactersIn: "@"))
        guard !l.isEmpty, !l.contains(" ") else { return }
        close()
        Task { await model.requestReviewers(key, logins: [l]) }
    }
}
