// Prints a process's accessibility tree, as VoiceOver would read it: ax PID [DEPTH]. "ax PID press LABEL" presses one.
import ApplicationServices

let args = CommandLine.arguments
guard args.count >= 2, let pid = Int32(args[1]) else { fatalError("usage: ax PID [press LABEL]") }

func get(_ e: AXUIElement, _ name: String) -> AnyObject? {
    var value: AnyObject?
    return AXUIElementCopyAttributeValue(e, name as CFString, &value) == .success ? value : nil
}
func line(_ e: AXUIElement) -> String {
    ["AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXLabel", "AXValue", "AXIndex", "AXARIAPosInSet", "AXARIASetSize", "AXSelected", "AXFocused"]
        .compactMap { name in
            guard let v = get(e, name) else { return nil }
            let text = "\(v)"
            return text.isEmpty ? nil : "\(name.dropFirst(2))=\(text)"
        }.joined(separator: " ")
}
func walk(_ e: AXUIElement, _ depth: Int, _ visit: (AXUIElement, Int) -> Void) {
    visit(e, depth)
    for child in get(e, "AXChildren") as? [AXUIElement] ?? [] { walk(child, depth + 1, visit) }
}
for window in get(AXUIElementCreateApplication(pid), "AXWindows") as? [AXUIElement] ?? [] {
    walk(window, 0) { e, depth in
        if args.count == 4, args[2] == "press" {
            if (get(e, "AXTitle") as? String ?? get(e, "AXDescription") as? String) == args[3] {
                print("press \(line(e)): \(AXUIElementPerformAction(e, "AXPress" as CFString).rawValue)")
                exit(0)
            }
            return
        }
        var actions: CFArray?
        AXUIElementCopyActionNames(e, &actions)
        print(String(repeating: "  ", count: depth) + line(e) + " actions=\((actions as? [String] ?? []).joined(separator: ","))")
    }
}
