"""Build per-beta Sparkle release notes so each beta user only sees changes since the build they run.

Sparkle's SUWKWebView adds the CSS class `sparkle-installed-version` to any element whose
`data-sparkle-version` matches the installed app's CFBundleVersion (our UTC timestamp build number).
By grouping commits since the last stable release into one `<section class="release" data-sparkle-version="...">`
per beta and hiding `.release.sparkle-installed-version` plus all older sibling sections with CSS:

- A user on the previous beta sees only the new beta's commits.
- A user who skipped several betas sees every beta newer than the one they have installed.
- A user upgrading from the last stable release (or an older build) sees every beta since that release.

Usage:
  python3 -I scripts/beta-notes.py --version 0.1.495 --build 202612212130 --repo sidpremkumar/clawban \\
    --html-out dist/beta-notes.html --notes-out dist/beta-notes.md
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
import html
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.request

STYLE_BLOCK = """<style>
.release.sparkle-installed-version, .release.sparkle-installed-version ~ .release { display: none; }
.release h4 { margin: 12px 0 4px; font-size: 1em; }
.release:first-of-type h4 { margin-top: 0; }
.release ul { margin: 0 0 6px; padding-left: 18px; }
</style>"""

BUILT_FROM_RE = re.compile(r"Built from `([0-9a-fA-F]+)`")
BUILD_NUM_RE = re.compile(r"build `([0-9A-Za-z._-]+)`")
SPARKLE_VERSION_RE = re.compile(r"<sparkle:version>([^<]+)</sparkle:version>")


@dataclass
class ReleaseSection:
    version: str
    build: str | None
    sha: str
    short_sha: str
    items: list[str]


def parse_built_from(body: str | None) -> str | None:
    if not body:
        return None
    match = BUILT_FROM_RE.search(body)
    return match.group(1) if match else None


def parse_build_number(body: str | None) -> str | None:
    if not body:
        return None
    match = BUILD_NUM_RE.search(body)
    return match.group(1) if match else None


def parse_sparkle_version(xml_text: str | None) -> str | None:
    if not xml_text:
        return None
    match = SPARKLE_VERSION_RE.search(xml_text)
    return match.group(1).strip() if match else None


def git(repo_dir: str, *args: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", "-C", repo_dir, *args],
        text=True,
        capture_output=True,
        check=check,
    )


def resolve_commit(repo_dir: str, rev: str | None) -> str | None:
    if not rev:
        return None
    result = git(repo_dir, "rev-parse", "--verify", "--quiet", f"{rev}^{{commit}}", check=False)
    if result.returncode != 0:
        return None
    return result.stdout.strip() or None


def short_sha(repo_dir: str, sha: str) -> str:
    result = git(repo_dir, "rev-parse", "--short", sha, check=False)
    return result.stdout.strip() or sha[:7]


def is_ancestor(repo_dir: str, older: str, newer: str) -> bool:
    result = git(repo_dir, "merge-base", "--is-ancestor", older, newer, check=False)
    return result.returncode == 0


def commits_in_range(repo_dir: str, lower: str | None, upper: str, limit: int = 100) -> list[str]:
    if lower is not None:
        if lower == upper:
            return []
        result = git(repo_dir, "log", f"-n{limit}", "--no-merges", "--pretty=%s", f"{lower}..{upper}", check=False)
    else:
        parent = resolve_commit(repo_dir, f"{upper}~1")
        if parent is not None:
            result = git(repo_dir, "log", "-n1", "--no-merges", "--pretty=%s", f"{parent}..{upper}", check=False)
        else:
            result = git(repo_dir, "log", "-n1", "--pretty=%s", upper, check=False)
    if result.returncode != 0:
        return []
    return [line.strip() for line in result.stdout.splitlines() if line.strip()]


def gh_json(path: str):
    result = subprocess.run(["gh", "api", path], text=True, capture_output=True, check=False)
    if result.returncode != 0 or not result.stdout.strip():
        return None
    try:
        return json.loads(result.stdout)
    except json.JSONDecodeError:
        return None


def fetch_releases(repo: str) -> list[dict]:
    """The newest 100 releases, and the last full release after them when more betas than that came since."""
    page = gh_json(f"repos/{repo}/releases?per_page=100")
    if not isinstance(page, list):
        return []
    if not any(isinstance(r, dict) and not r.get("prerelease") and not r.get("draft") for r in page):
        latest = gh_json(f"repos/{repo}/releases/latest")
        if isinstance(latest, dict) and latest.get("tag_name"):
            page.append(latest)
    return page


def fetch_appcast_version(release: dict) -> str | None:
    assets = release.get("assets") or []
    appcast = next((a for a in assets if isinstance(a, dict) and a.get("name") == "appcast.xml"), None)
    if not appcast:
        return None

    download_url = appcast.get("browser_download_url")
    if isinstance(download_url, str) and download_url.startswith(("https://", "http://")):
        try:
            with urllib.request.urlopen(download_url, timeout=10) as response:
                xml_text = response.read().decode("utf-8", errors="replace")
            version = parse_sparkle_version(xml_text)
            if version:
                return version
        except (urllib.error.URLError, TimeoutError, OSError):
            pass

    api_url = appcast.get("url")
    if isinstance(api_url, str) and api_url.startswith("https://"):
        result = subprocess.run(
            ["gh", "api", "-H", "Accept: application/octet-stream", api_url],
            text=True,
            capture_output=True,
            check=False,
        )
        if result.returncode == 0:
            return parse_sparkle_version(result.stdout)
    return None


def parse_override_items(override_notes: str) -> list[str]:
    items: list[str] = []
    for raw in override_notes.splitlines():
        line = raw.strip()
        if not line:
            continue
        if line.startswith("- "):
            line = line[2:].strip()
        if line:
            items.append(line)
    return items


def build_sections(
    repo_dir: str,
    version: str,
    build: str,
    head: str,
    releases: list[dict],
    override_notes: str | None = None,
) -> list[ReleaseSection]:
    head_sha = resolve_commit(repo_dir, head)
    if not head_sha:
        raise ValueError(f"Could not resolve commit: {head}")
    head_short = short_sha(repo_dir, head_sha)

    versioned = [
        r for r in releases
        if isinstance(r, dict)
        and not r.get("draft")
        and isinstance(r.get("tag_name"), str)
        and r["tag_name"].startswith("v")
    ]

    raw_betas: list[dict] = []
    last_stable: dict | None = None
    for release in versioned:
        if release.get("prerelease"):
            raw_betas.append(release)
        else:
            last_stable = release
            break

    floor_sha: str | None = None
    if last_stable is not None:
        candidate = resolve_commit(repo_dir, parse_built_from(last_stable.get("body")))
        if candidate and is_ancestor(repo_dir, candidate, head_sha):
            floor_sha = candidate

    kept_betas: list[tuple[dict, str, str, str | None]] = []
    upper_sha = head_sha
    for release in raw_betas:
        sha = resolve_commit(repo_dir, parse_built_from(release.get("body")))
        if not sha or not is_ancestor(repo_dir, sha, upper_sha):
            continue
        if floor_sha and not is_ancestor(repo_dir, floor_sha, sha):
            continue
        kept_betas.append((
            release,
            sha,
            short_sha(repo_dir, sha),
            parse_build_number(release.get("body")),
        ))
        upper_sha = sha

    missing_indices = [idx for idx, entry in enumerate(kept_betas) if entry[3] is None]
    if missing_indices:
        with ThreadPoolExecutor(max_workers=min(8, len(missing_indices))) as pool:
            fetched = list(pool.map(lambda idx: fetch_appcast_version(kept_betas[idx][0]), missing_indices))
        for idx, fetched_build in zip(missing_indices, fetched):
            release, sha, s_sha, _ = kept_betas[idx]
            kept_betas[idx] = (release, sha, s_sha, fetched_build)

    chain: list[tuple[str, str | None, str, str]] = [(version, build, head_sha, head_short)]
    for release, sha, s_sha, build_num in kept_betas:
        display_version = release["tag_name"].lstrip("v")
        chain.append((display_version, build_num, sha, s_sha))

    sections: list[ReleaseSection] = []
    for idx, (ver, build_num, sha, s_sha) in enumerate(chain):
        lower = chain[idx + 1][2] if idx + 1 < len(chain) else floor_sha
        if idx == 0 and override_notes and override_notes.strip():
            items = parse_override_items(override_notes)
        else:
            items = commits_in_range(repo_dir, lower, sha)
        if not items:
            items = [f"Rebuilt from {s_sha}"]
        sections.append(ReleaseSection(version=ver, build=build_num, sha=sha, short_sha=s_sha, items=items))
    return sections


def render_appcast_html(sections: list[ReleaseSection]) -> str:
    parts = [STYLE_BLOCK]
    for section in sections:
        if section.build:
            version_attr = f' data-sparkle-version="{html.escape(section.build, quote=True)}"'
        else:
            version_attr = ""
        bullets = "\n".join(f"<li>{html.escape(item, quote=True)}</li>" for item in section.items)
        parts.append(
            f'<section class="release"{version_attr}>\n'
            f"<h4>{html.escape(section.version, quote=True)}</h4>\n"
            f"<ul>\n{bullets}\n</ul>\n"
            f"</section>"
        )
    return "\n".join(parts) + "\n"


def render_current_notes(sections: list[ReleaseSection], override_notes: str | None = None) -> str:
    if override_notes and override_notes.strip():
        return override_notes.strip() + "\n"
    return "\n".join(f"- {item}" for item in sections[0].items) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True, help="Display version for the new beta (e.g. 0.1.495)")
    parser.add_argument("--build", required=True, help="Sparkle build number / CFBundleVersion (e.g. 202612212130)")
    parser.add_argument("--head", default="HEAD", help="Git ref for the new beta (default: HEAD)")
    parser.add_argument("--repo-dir", default=".", help="Path to git repository (default: .)")
    parser.add_argument("--repo", help="GitHub owner/repo to query releases from via gh")
    parser.add_argument("--releases-json", help="Read GitHub releases JSON from a local file instead of calling gh")
    parser.add_argument("--dry-run", action="store_true", help="Skip querying GitHub releases")
    parser.add_argument("--override-notes", default=None, help="Explicit release notes for the current build")
    parser.add_argument("--html-out", required=True, help="Write Sparkle <description> HTML to this path")
    parser.add_argument("--notes-out", required=True, help="Write GitHub release markdown notes to this path")
    args = parser.parse_args(argv)

    override_notes = args.override_notes if args.override_notes is not None else os.environ.get("CLAWBAN_RELEASE_NOTES")

    releases: list[dict] = []
    if args.releases_json:
        with open(args.releases_json, encoding="utf-8") as f:
            data = json.load(f)
            if isinstance(data, list):
                releases = data
    elif not args.dry_run and args.repo:
        releases = fetch_releases(args.repo)

    sections = build_sections(
        repo_dir=args.repo_dir,
        version=args.version,
        build=args.build,
        head=args.head,
        releases=releases,
        override_notes=override_notes,
    )

    with open(args.html_out, "w", encoding="utf-8") as f:
        f.write(render_appcast_html(sections))
    with open(args.notes_out, "w", encoding="utf-8") as f:
        f.write(render_current_notes(sections, override_notes=override_notes))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
