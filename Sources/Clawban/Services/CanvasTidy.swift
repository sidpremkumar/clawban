import Foundation

/// Keeping a board's canvases few. Over a long project mates publish canvas after canvas (sketches, one-off
/// explanations, a plan per mission) and the one that matters gets buried, so they tidy as they go: fold what's still
/// useful into the main canvas and delete the rest with `clawban_canvas_delete`. These are the rules for what each
/// caller may delete, and the nudge `clawban_canvas_publish` and `clawban_canvas_list` add once there are too many.
enum CanvasTidy {
    /// More canvases than this (on the board for its captain and minion, in the mission for a mission's mate) and the
    /// tools ask the caller to tidy up.
    static let threshold = 6
    /// How many canvases the nudge names.
    static let listed = 8

    /// The mission a canvas belongs to: the one it was drawn for, else the one that shows it as its plan.
    static func mission(of c: MateCanvas, on board: Board) -> Mission? {
        let missions = board.allMissions
        return c.missionID.flatMap { id in missions.first { $0.id == id } } ?? missions.first { $0.canvasID == c.id }
    }

    /// Why the caller may not delete `c`, or nil when it may. `callerMission` is the caller's mission when it is a
    /// mission's own mate: it tidies only that mission's canvases. Everyone else leaves alone the canvases of an open
    /// mission that has its own mate. No one deletes an open mission's plan, or a favorite unless the user asked.
    static func refusal(_ c: MateCanvas, board: Board, callerMission: UUID?, includeFavorites: Bool) -> String? {
        let owner = mission(of: c, on: board)
        if let callerMission {
            guard let owner, owner.id == callerMission else {
                return owner.map { "it belongs to mission \"\($0.title)\", not yours" }
                    ?? "it is the board's, not your mission's (ask the board's captain with clawban_post_to_board)"
            }
        } else if let owner, owner.isOpen, owner.mate != nil {
            return "it belongs to mission \"\(owner.title)\", which is still open and has its own mate"
        }
        if let owner, owner.isOpen, owner.canvasID == c.id {
            return "it is the plan of mission \"\(owner.title)\", which is still open: update it instead"
        }
        if c.isFavorite && !includeFavorites {
            return "it is a favorite (a main canvas): delete it only if the user asked, with include_favorites: true"
        }
        return nil
    }

    /// The canvases counted against `threshold` for this caller.
    static func scope(board: Board, callerMission: UUID?) -> [MateCanvas] {
        board.boardCanvases.filter { c in
            let owner = mission(of: c, on: board)
            if let callerMission { return owner?.id == callerMission }
            return !(owner.map { $0.isOpen && $0.mate != nil } ?? false)
        }
    }

    /// The canvases this caller may tidy away, least recently updated first.
    static func candidates(board: Board, callerMission: UUID?, excluding id: String? = nil) -> [MateCanvas] {
        board.boardCanvases
            .filter { $0.id != id && refusal($0, board: board, callerMission: callerMission, includeFavorites: false) == nil }
            .sorted { $0.updatedAt != $1.updatedAt ? $0.updatedAt < $1.updatedAt : $0.id < $1.id }
    }

    /// The ask to tidy up, naming the canvases that could go; nil until there are more than `threshold` and one can go.
    static func nudge(board: Board, callerMission: UUID?, justPublished: String? = nil, now: Date = .now) -> String? {
        let count = scope(board: board, callerMission: callerMission).count
        guard count > threshold else { return nil }
        let list = candidates(board: board, callerMission: callerMission, excluding: justPublished)
        guard !list.isEmpty else { return nil }
        let place = callerMission == nil ? "\"\(board.name)\"" : "Your mission"
        var lines = list.prefix(listed).map { c in
            "- \(c.title) — id \(c.id), updated \(age(c.updatedAt, now: now))" + (c.summary.map { ": \($0)" } ?? "")
        }
        if list.count > listed { lines.append("- …and \(list.count - listed) more (clawban_canvas_list)") }
        return "Tidy up: \(place) has \(count) canvases now, which buries the ones that matter. Fold whatever is still "
            + "useful from these into the main canvas (or one that replaces several), then delete the rest in one call "
            + "with clawban_canvas_delete {ids: [...]}. Oldest first:\n" + lines.joined(separator: "\n")
    }

    /// "5m ago", "3h ago", "2d ago".
    static func age(_ date: Date, now: Date = .now) -> String {
        let s = max(0, now.timeIntervalSince(date))
        if s < 3600 { return "\(max(1, Int(s / 60)))m ago" }
        if s < 86400 { return "\(Int(s / 3600))h ago" }
        return "\(Int(s / 86400))d ago"
    }
}
