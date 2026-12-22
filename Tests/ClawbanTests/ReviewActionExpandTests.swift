import XCTest
@testable import Clawban

/// `ReviewAction.expand` fills placeholders in one pass: each placeholder becomes a quoted reference to an environment
/// variable holding the PR's value, so text in a PR's title or branch names never reaches the shell's parser and is
/// never read as a placeholder.
final class ReviewActionExpandTests: XCTestCase {
    private func context(title: String = "", head: String = "", base: String = "") -> ReviewAction.Context {
        var c = ReviewAction.Context(key: PRKey(repo: "o/r", number: 7))
        c.title = title; c.head = head; c.base = base
        return c
    }

    private func ref(_ name: String) -> String { "\"${CLAWBAN_\(name)}\"" }

    private let placeholderTexts = ["{url}", "$REPO", "${PR_NUMBER}", "{title}", "$PR_TITLE", "{head}", "$BASE_BRANCH",
                                    "a {url} b $REPO_NAME c", "{title}{title}", "${CLAWBAN_PR_URL}"]

    func testEverySpellingBecomesAQuotedReference() {
        let c = context(title: "T", head: "h", base: "b")
        let braces = ReviewAction.expand("{url} {number} {repo} {owner} {name} {head} {base} {title}", context: c)
        let dollars = ReviewAction.expand("$PR_URL $PR_NUMBER $REPO $OWNER $REPO_NAME $HEAD_BRANCH $BASE_BRANCH $PR_TITLE", context: c)
        let braced = ReviewAction.expand("${PR_URL} ${PR_NUMBER} ${REPO} ${OWNER} ${REPO_NAME} ${HEAD_BRANCH} ${BASE_BRANCH} ${PR_TITLE}", context: c)
        let want = ["PR_URL", "PR_NUMBER", "REPO", "OWNER", "REPO_NAME", "HEAD_BRANCH", "BASE_BRANCH", "PR_TITLE"].map(ref).joined(separator: " ")
        XCTAssertEqual(braces, want)
        XCTAssertEqual(dollars, want)
        XCTAssertEqual(braced, want)
    }

    func testPreviewWritesEachValueSingleQuoted() {
        let c = context(title: "T", head: "h", base: "b")
        XCTAssertEqual(ReviewAction.expand("{url} $PR_NUMBER ${REPO} {owner} {name} {head} {base} {title}", context: c, as: .preview),
                       "'https://github.com/o/r/pull/7' '7' 'o/r' 'o' 'r' 'h' 'b' 'T'")
    }

    func testEnvironmentCarriesTheValuesOnOneLine() {
        let env = context(title: "a\nb\0c", head: "h", base: "b").environment
        XCTAssertEqual(env, ["CLAWBAN_PR_URL": "https://github.com/o/r/pull/7", "CLAWBAN_PR_NUMBER": "7", "CLAWBAN_REPO": "o/r",
                             "CLAWBAN_OWNER": "o", "CLAWBAN_REPO_NAME": "r", "CLAWBAN_HEAD_BRANCH": "h",
                             "CLAWBAN_BASE_BRANCH": "b", "CLAWBAN_PR_TITLE": "a bc"])
        let a = ReviewAction(title: "t", symbol: nil, command: "x")
        let run = a.invocation(for: PRKey(repo: "o/r", number: 7), base: ["PATH": "/bin", "CLAWBAN_REPO": "stale"])
        XCTAssertEqual(run.environment["PATH"], "/bin")
        XCTAssertEqual(run.environment["CLAWBAN_REPO"], "o/r")
    }

    func testValuesNeverAppearInTheCommand() {
        for v in placeholderTexts + ["it's", "a\"b", "`x`", "$(x)", "a; b"] {
            let c = context(title: v, head: v, base: v)
            XCTAssertEqual(ReviewAction.expand("x {title} $HEAD_BRANCH ${BASE_BRANCH} y", context: c),
                           "x \(ref("PR_TITLE")) \(ref("HEAD_BRANCH")) \(ref("BASE_BRANCH")) y", v)
        }
    }

    func testPreviewOfPlaceholderTextStaysLiteral() {
        for v in placeholderTexts {
            XCTAssertEqual(ReviewAction.expand("{title} $PR_TITLE {head} $BASE_BRANCH", context: context(title: v, head: v, base: v), as: .preview),
                           Array(repeating: "'" + v + "'", count: 4).joined(separator: " "), v)
        }
    }

    func testReferenceSuitsTheQuotesAroundIt() {
        let c = context()
        XCTAssertEqual(ReviewAction.expand("echo \"$PR_TITLE\"", context: c), "echo \"${CLAWBAN_PR_TITLE}\"")
        XCTAssertEqual(ReviewAction.expand("echo \"title: {title}!\"", context: c), "echo \"title: ${CLAWBAN_PR_TITLE}!\"")
        XCTAssertEqual(ReviewAction.expand("echo '{title}'", context: c), "echo ''\"${CLAWBAN_PR_TITLE}\"''")
        XCTAssertEqual(ReviewAction.expand("echo \"a \\\" {title}\"", context: c), "echo \"a \\\" ${CLAWBAN_PR_TITLE}\"")
        XCTAssertEqual(ReviewAction.expand("echo \\$PR_TITLE {title}", context: c), "echo \\$PR_TITLE \(ref("PR_TITLE"))")
        XCTAssertEqual(ReviewAction.expand("echo \"it's\" {title}", context: c), "echo \"it's\" \(ref("PR_TITLE"))")
    }

    func testQuotingKeepsAwkwardValuesOneWordOnOneLine() {
        XCTAssertEqual(ReviewAction.quoted("it's"), "'it'\\''s'")
        XCTAssertEqual(ReviewAction.quoted("a \"b\" `c` $(d); e"), "'a \"b\" `c` $(d); e'")
        XCTAssertEqual(ReviewAction.quoted("one\ntwo\r\nthree\rfour"), "'one two  three four'")
        XCTAssertEqual(ReviewAction.quoted("nul\0here"), "'nulhere'")
    }

    func testLongestDollarNameWins() {
        let c = context()
        XCTAssertEqual(ReviewAction.expand("$REPO_NAME", context: c), ref("REPO_NAME"))
        XCTAssertEqual(ReviewAction.expand("$REPO/$REPO_NAME", context: c), ref("REPO") + "/" + ref("REPO_NAME"))
    }

    func testBareDollarNameNeedsAWordBoundary() {
        let c = context(title: "T")
        XCTAssertEqual(ReviewAction.expand("$REPOSITORY $PR_URLS $REPO_X $PR_TITLE2", context: c), "$REPOSITORY $PR_URLS $REPO_X $PR_TITLE2")
        XCTAssertEqual(ReviewAction.expand("$REPO. $REPO-y", context: c), "\(ref("REPO")). \(ref("REPO"))-y")
        XCTAssertEqual(ReviewAction.expand("${REPO}SITORY {repo}SITORY", context: c), "\(ref("REPO"))SITORY \(ref("REPO"))SITORY")
    }

    func testUnknownPlaceholdersAreLeftAlone() {
        XCTAssertEqual(ReviewAction.expand("{nope} $NOPE ${NOPE} $ { }", context: context()), "{nope} $NOPE ${NOPE} $ { }")
    }

    /// Round trip through zsh with the environment the runner passes: whatever quotes the template puts around a
    /// placeholder, `printf` prints each value back unchanged (line breaks as spaces, NULs dropped) and nothing else.
    func testRoundTripsThroughZshAsOneWordEach() async {
        let values = ["{url}", "$REPO", "${PR_NUMBER}", "{title}", "$PR_TITLE", "${CLAWBAN_PR_URL}", "it's", "''", "'", "a\"b",
                      "\"", "`x`", "$(x)", "a; b", "a && b", "a | b", "x > y", "line1\nline2", "cr\rlf\r\n", "nul\0here", "\\",
                      "\\'", "*", "~", "$HOME", "-n", "--", "%s %d", "!!", "#hash", "{head}'{base}", "' {url} '", "",
                      " lead and trail ", "tab\there", "ünïcødé 🚀"]
        let templates: [(String, (String) -> String)] = [
            ("printf '%s\\n' {head} {base} {title}", { "\($0)\n\($0)\n\($0)\n" }),
            ("printf '%s\\n' \"$HEAD_BRANCH\" \"${BASE_BRANCH}\" \"<{title}>\"", { "\($0)\n\($0)\n<\($0)>\n" }),
            ("printf '%s\\n' '{head}' '[$BASE_BRANCH]' x'{title}'y", { "\($0)\n[\($0)]\nx\($0)y\n" }),
            ("printf '%s\\n' $HEAD_BRANCH\"|\"$PR_TITLE", { "\($0)|\($0)\n" }),
        ]
        for v in values {
            let line = ReviewAction.oneLine(v)
            let ctx = context(title: v, head: v, base: v)
            let env = ["PATH": "/usr/bin:/bin"].merging(ctx.environment) { _, pr in pr }
            for (template, want) in templates {
                let cmd = ReviewAction.expand(template, context: ctx)
                let out = await ProcessRunner.run("/bin/zsh", arguments: ["-fc", cmd], environment: env, timeout: 10)
                let label = "\(v.debugDescription) in \(template)"
                XCTAssertEqual(out.status, 0, "\(label): \(out.stderr)")
                XCTAssertEqual(out.stderr, "", label)
                XCTAssertEqual(out.stdout, want(line), label)
            }
        }
    }
}
