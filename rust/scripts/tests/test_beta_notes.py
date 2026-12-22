"""scripts/beta-notes.py: what each copy sees in Sparkle's update window. Ports BetaReleaseNotesTests.swift."""
import functools
import http.server
import json
import threading
import unittest

from support import ROOT, RepoTest, run

SPARKLE = 'xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle"'

# Shows the notes in a real WKWebView, marked the way Sparkle's SUWKWebView.m marks the installed build, and prints the
# versions still visible. The page answers through its title, which needs no callback.
VISIBLE = r"""
ObjC.import("WebKit");
function run([path, installed]) {
  const html = $.NSString.stringWithContentsOfFileEncodingError(path, $.NSUTF8StringEncoding, null);
  const script = `
    document.querySelectorAll('[data-sparkle-version="${installed}"]')
    .forEach(installedVersionElement =>
    installedVersionElement.classList.add('sparkle-installed-version')
    );
    document.title = "visible:" + Array.from(document.querySelectorAll('section.release'))
      .filter(el => getComputedStyle(el).display !== 'none')
      .map(el => el.querySelector('h4').textContent.trim()).join(' ');`;
  const content = $.WKUserContentController.alloc.init;
  content.addUserScript($.WKUserScript.alloc.initWithSourceInjectionTimeForMainFrameOnly(script, 1, true));
  const config = $.WKWebViewConfiguration.alloc.init;
  config.userContentController = content;
  const view = $.WKWebView.alloc.initWithFrameConfiguration($.NSMakeRect(0, 0, 480, 320), config);
  view.loadHTMLStringBaseURL(html, $());
  for (let i = 0; i < 300; i++) {
    $.NSRunLoop.currentRunLoop.runUntilDate($.NSDate.dateWithTimeIntervalSinceNow(0.1));
    const title = ObjC.unwrap(view.title) || "";
    if (title.startsWith("visible:")) return title.slice(8);
  }
  throw new Error("the page never loaded");
}
"""


def release(version, sha, build=None, prerelease=True, **more):
    marker = f"Built from `{sha}`" + (f" (build `{build}`)." if build else ".")
    return {"tag_name": f"v{version}", "draft": False, "prerelease": prerelease, "body": f"- Old\n\n{marker}", **more}


class BetaNotes(RepoTest):
    def notes(self, version, *more, releases=None):
        """The GitHub notes and Sparkle's HTML for `version`, build 202612200300."""
        args = ["--repo-dir", self.repo, "--version", version, "--build", "202612200300", *more]
        if releases is not None:
            (self.dir / "releases.json").write_text(json.dumps(releases))
            args += ["--releases-json", self.dir / "releases.json"]
        out = self.dir / "notes.html", self.dir / "notes.md"
        run("/usr/bin/python3", "-I", ROOT / "scripts/beta-notes.py", *args, "--html-out", out[0], "--notes-out", out[1],
            env=self.env)
        return out[1].read_text(), out[0].read_text()

    def serve(self, body):
        """An address on this Mac that answers with `body`."""
        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                self.send_response(200)
                self.end_headers()
                self.wfile.write(body.encode())

            def log_message(self, *args):
                pass

        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=functools.partial(server.serve_forever, 0.05), daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        return f"http://127.0.0.1:{server.server_address[1]}/appcast.xml"

    def test_partitions_commits_per_beta_stops_at_stable_and_survives_the_promote_rewrite(self):
        pre_stable = self.commit("Pre-stable change", "a.txt")
        stable = self.commit("Stable release commit", "b.txt")
        self.commit("Beta 12 change A", "c.txt")
        beta12 = self.commit("Beta 12 change B", "d.txt")
        beta13 = self.commit("Beta 13 <xml> & ]]> fix", "e.txt")
        self.commit("Beta 14 latest change", "f.txt")
        # Beta 13's body has no build number, so it is read from its appcast.
        appcast = self.serve(f"<rss {SPARKLE}><channel><item><sparkle:version>202612200200</sparkle:version></item></channel></rss>")
        notes, html = self.notes("0.1.14", releases=[
            {"tag_name": "beta-feed", "draft": False, "prerelease": True, "body": "Rolling feed"},
            {**release("0.1.14", beta13), "draft": True},
            release("0.1.13", beta13, assets=[{"name": "appcast.xml", "browser_download_url": appcast}]),
            release("0.1.12", beta12, "202612200100", assets=[]),
            release("0.1.10", stable, prerelease=False, assets=[]),
            release("0.1.9", pre_stable, "202612190000", assets=[]),
        ])
        self.assertEqual(notes, "- Beta 14 latest change\n")
        for build in ("202612200300", "202612200200", "202612200100"):
            self.assertIn(f'<section class="release" data-sparkle-version="{build}">', html)
        for item in ("Beta 14 latest change", "Beta 13 &lt;xml&gt; &amp; ]]&gt; fix", "Beta 12 change B", "Beta 12 change A"):
            self.assertIn(f"<li>{item}</li>", html)
        self.assertNotIn("Stable release commit", html)
        self.assertNotIn("Pre-stable change", html)

        # In the appcast the Rune scripts write, it is valid XML, and promoting can replace it.
        path = self.dir / "appcast.xml"
        path.write_text(run(ROOT / "scripts/rune/appcast.sh", "0.1.14", "202612200300", "https://example.com/a.zip",
                            'sparkle:edSignature="abc" length="1"', self.dir / "notes.html").stdout)
        run("/usr/bin/xmllint", "--noout", path)
        promote = (ROOT / "scripts/rune/promote-release.sh").read_text()
        rewrite = next(line.strip().rstrip(" \\").strip("'") for line in promote.splitlines() if "s{<description>" in line)
        self.assertIn(rewrite, (ROOT / "scripts/promote-release.sh").read_text(), "both promote scripts rewrite alike")
        run("/usr/bin/perl", "-0pi", "-e", rewrite, path, env={**self.env, "NOTES_HTML": "<li>Promoted release</li>"})
        run("/usr/bin/xmllint", "--noout", path)
        self.assertIn("<li>Promoted release</li>", path.read_text())
        self.assertNotIn("data-sparkle-version", path.read_text())

    def test_sparkles_web_view_hides_the_installed_and_older_betas(self):
        stable = self.commit("Stable", "s.txt")
        beta12 = self.commit("Beta 12 change", "b12.txt")
        beta13 = self.commit("Beta 13 change", "b13.txt")
        self.commit("Beta 14 change", "b14.txt")
        self.notes("0.1.14", releases=[
            release("0.1.13", beta13, "202612200200"),
            release("0.1.12", beta12, "202612200100"),
            release("0.1.10", stable, prerelease=False),
        ])
        script = self.dir / "visible.js"
        script.write_text(VISIBLE)
        for installed, visible in [
            ("202612200200", "0.1.14"),                # the previous beta
            ("202612200100", "0.1.14 0.1.13"),         # skipped one
            ("202612190000", "0.1.14 0.1.13 0.1.12"),  # the last release
        ]:
            shown = run("/usr/bin/osascript", "-l", "JavaScript", script, self.dir / "notes.html", installed)
            self.assertEqual(shown.stdout.strip(), visible, f"from {installed}")

    def test_a_rebuilt_beta_keeps_its_marker_and_dry_run_and_override_work(self):
        stable = self.commit("Stable", "s.txt")
        same = self.commit("Feature X", "x.txt")
        releases = [
            release("0.1.12", same, "202612200200"),
            release("0.1.11", same, "202612200100"),
            release("0.1.10", stable, prerelease=False),
        ]
        _, html = self.notes("0.1.13", releases=releases)
        self.assertIn('data-sparkle-version="202612200200"', html)
        self.assertIn('data-sparkle-version="202612200100"', html)
        self.assertIn("Rebuilt from", html)

        notes, html = self.notes("0.1.13", "--override-notes", "- Custom note A\n- Custom note B", releases=releases)
        self.assertEqual(notes, "- Custom note A\n- Custom note B\n")
        for item in ("Custom note A", "Custom note B", "Feature X"):
            self.assertIn(f"<li>{item}</li>", html)

        notes, html = self.notes("0.1.13", "--dry-run")
        self.assertEqual(notes, "- Feature X\n")
        self.assertIn('data-sparkle-version="202612200300"', html)
        self.assertIn("<li>Feature X</li>", html)

    def test_the_last_release_is_found_behind_more_betas_than_one_page_holds(self):
        stable = self.commit("Stable", "s.txt")
        self.commit("Feature A", "a.txt")
        beta = self.commit("Feature B", "b.txt")
        self.commit("Feature C", "c.txt")
        answers = {
            "repos/o/r/releases?per_page=100": [release("0.1.12", beta, "202612200200")],
            "repos/o/r/releases/latest": release("0.1.10", stable, prerelease=False),
        }
        gh = self.dir / "bin/gh"
        gh.parent.mkdir()
        gh.write_text(f"#!/usr/bin/python3 -I\nimport json, sys\nprint(json.dumps({answers!r}[sys.argv[2]]))\n")
        gh.chmod(0o755)
        self.env["PATH"] = f"{gh.parent}:{self.env['PATH']}"
        _, html = self.notes("0.1.13", "--repo", "o/r")
        for item in ("Feature A", "Feature B", "Feature C"):
            self.assertIn(f"<li>{item}</li>", html)
        self.assertNotIn("<li>Stable</li>", html)


if __name__ == "__main__":
    unittest.main()
