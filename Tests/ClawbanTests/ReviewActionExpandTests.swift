import XCTest
@testable import Clawban

/// `ReviewAction.expand` fills placeholders in one pass: every placeholder becomes exactly one quoted shell word, and
/// text inside a PR's title or branch names is never read as a placeholder.
final class ReviewActionExpandTests: XCTestCase {
    private func context(title: String = "", head: String = "", base: String = "") -> ReviewAction.Context {
        var c = ReviewAction.Context(key: PRKey(repo: "o/r", number: 7))
        c.title = title; c.head = head; c.base = base
        return c
    }

    private let placeholderTexts = ["{url}", "$REPO", "${PR_NUMBER}", "{title}", "$PR_TITLE", "{head}", "$BASE_BRANCH",
                                    "a {url} b $REPO_NAME c", "{title}{title}"]

    func testEverySpellingExpandsToTheQuotedValue() {
        let c = context(title: "T", head: "h", base: "b")
        let braces = ReviewAction.expand("{url} {number} {repo} {owner} {name} {head} {base} {title}", context: c)
        let dollars = ReviewAction.expand("$PR_URL $PR_NUMBER $REPO $OWNER $REPO_NAME $HEAD_BRANCH $BASE_BRANCH $PR_TITLE", context: c)
        let braced = ReviewAction.expand("${PR_URL} ${PR_NUMBER} ${REPO} ${OWNER} ${REPO_NAME} ${HEAD_BRANCH} ${BASE_BRANCH} ${PR_TITLE}", context: c)
        let want = "'https://github.com/o/r/pull/7' '7' 'o/r' 'o' 'r' 'h' 'b' 'T'"
        XCTAssertEqual(braces, want)
        XCTAssertEqual(dollars, want)
        XCTAssertEqual(braced, want)
    }

    func testTitleWithPlaceholderTextStaysLiteral() {
        for v in placeholderTexts {
            let quoted = "'" + v + "'"
            XCTAssertEqual(ReviewAction.expand("x {title} y", context: context(title: v)), "x \(quoted) y", v)
            XCTAssertEqual(ReviewAction.expand("x $PR_TITLE y", context: context(title: v)), "x \(quoted) y", v)
            XCTAssertEqual(ReviewAction.expand("x ${PR_TITLE} y", context: context(title: v)), "x \(quoted) y", v)
        }
    }

    func testBranchesWithPlaceholderTextStayLiteral() {
        for v in placeholderTexts {
            let quoted = "'" + v + "'"
            XCTAssertEqual(ReviewAction.expand("{head} {base}", context: context(head: v, base: "main")), "\(quoted) 'main'", v)
            XCTAssertEqual(ReviewAction.expand("$HEAD_BRANCH $BASE_BRANCH", context: context(head: "f", base: v)), "'f' \(quoted)", v)
            XCTAssertEqual(ReviewAction.expand("{head} {base} {title}", context: context(title: v, head: v, base: v)),
                           [quoted, quoted, quoted].joined(separator: " "), v)
        }
    }

    func testQuotingKeepsAwkwardTitlesOneWordOnOneLine() {
        XCTAssertEqual(ReviewAction.quoted("it's"), "'it'\\''s'")
        XCTAssertEqual(ReviewAction.quoted("a \"b\" `c` $(d); e"), "'a \"b\" `c` $(d); e'")
        XCTAssertEqual(ReviewAction.quoted("one\ntwo\r\nthree\rfour"), "'one two  three four'")
        XCTAssertEqual(ReviewAction.quoted("nul\0here"), "'nulhere'")
        let out = ReviewAction.expand("echo {title}", context: context(title: "a'b\"c`d$(e);f\ng\0h"))
        XCTAssertEqual(out, "echo 'a'\\''b\"c`d$(e);f gh'")
        XCTAssertFalse(out.contains("\n"))
    }

    func testLongestDollarNameWins() {
        let c = context()
        XCTAssertEqual(ReviewAction.expand("$REPO_NAME", context: c), "'r'")
        XCTAssertEqual(ReviewAction.expand("$REPO/$REPO_NAME", context: c), "'o/r'/'r'")
    }

    func testBareDollarNameNeedsAWordBoundary() {
        let c = context(title: "T")
        XCTAssertEqual(ReviewAction.expand("$REPOSITORY $PR_URLS $REPO_X $PR_TITLE2", context: c), "$REPOSITORY $PR_URLS $REPO_X $PR_TITLE2")
        XCTAssertEqual(ReviewAction.expand("$REPO. $REPO/x $REPO-y $REPO", context: c), "'o/r'. 'o/r'/x 'o/r'-y 'o/r'")
        XCTAssertEqual(ReviewAction.expand("${REPO}SITORY", context: c), "'o/r'SITORY")
        XCTAssertEqual(ReviewAction.expand("{repo}SITORY", context: c), "'o/r'SITORY")
    }

    func testUnknownPlaceholdersAreLeftAlone() {
        XCTAssertEqual(ReviewAction.expand("{nope} $NOPE ${NOPE} $ { }", context: context()), "{nope} $NOPE ${NOPE} $ { }")
    }

    /// Round trip through zsh: `printf '%s\n' {head} {base} {title}` prints each value back unchanged (line breaks
    /// as spaces, NULs dropped) and nothing else, so every placeholder stayed one word.
    func testRoundTripsThroughZshAsOneWordEach() async {
        let values = ["{url}", "$REPO", "${PR_NUMBER}", "{title}", "$PR_TITLE", "it's", "''", "'", "a\"b", "`x`", "$(x)",
                      "a; b", "a && b", "a | b", "x > y", "line1\nline2", "cr\rlf\r\n", "nul\0here", "\\", "\\'", "*", "~",
                      "$HOME", "-n", "--", "%s %d", "!!", "#hash", "{head}'{base}", "' {url} '", "", " lead and trail ",
                      "tab\there", "ünïcødé 🚀"]
        for v in values {
            let ctx = context(title: v, head: v, base: v)
            let cmd = ReviewAction.expand("printf '%s\\n' {head} {base} {title}", context: ctx)
            let out = await ProcessRunner.run("/bin/zsh", arguments: ["-c", cmd], timeout: 10)
            let line = String(String.UnicodeScalarView(v.unicodeScalars.compactMap { $0 == "\0" ? nil : ($0 == "\n" || $0 == "\r" ? " " : $0) }))
            XCTAssertEqual(out.status, 0, "\(v.debugDescription): \(out.stderr)")
            XCTAssertEqual(out.stderr, "", v.debugDescription)
            XCTAssertEqual(out.stdout, String(repeating: line + "\n", count: 3), v.debugDescription)
        }
    }
}
