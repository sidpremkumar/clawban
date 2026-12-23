//! Per-beta Sparkle release notes generator (replaces `scripts/beta-notes.py`).

use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

use serde::Deserialize;

use crate::sys;

const STYLE_BLOCK: &str = "<style>\n\
.release.sparkle-installed-version, .release.sparkle-installed-version ~ .release { display: none; }\n\
.release h4 { margin: 12px 0 4px; font-size: 1em; }\n\
.release:first-of-type h4 { margin-top: 0; }\n\
.release ul { margin: 0 0 6px; padding-left: 18px; }\n\
</style>";

#[derive(Debug, Clone, Deserialize)]
struct ReleaseAsset {
    name: Option<String>,
    browser_download_url: Option<String>,
    url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct Release {
    tag_name: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    body: Option<String>,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

struct ReleaseSection {
    version: String,
    build: Option<String>,
    items: Vec<String>,
}

fn parse_built_from(body: Option<&str>) -> Option<String> {
    let body = body?;
    let start = body.find("Built from `")? + "Built from `".len();
    let rest = &body[start..];
    let end = rest.find('`')?;
    let sha = &rest[..end];
    if !sha.is_empty() && sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(sha.to_owned())
    } else {
        None
    }
}

fn parse_build_number(body: Option<&str>) -> Option<String> {
    let body = body?;
    let start = body.find("build `")? + "build `".len();
    let rest = &body[start..];
    let end = rest.find('`')?;
    let build = &rest[..end];
    if !build.is_empty()
        && build
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        Some(build.to_owned())
    } else {
        None
    }
}

fn parse_sparkle_version(xml_text: &str) -> Option<String> {
    let open = "<sparkle:version>";
    let close = "</sparkle:version>";
    let start = xml_text.find(open)? + open.len();
    let rest = &xml_text[start..];
    let end = rest.find(close)?;
    let inside = &rest[..end];
    if inside.contains('<') {
        return None;
    }
    let trimmed = inside.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn git_output(repo_dir: &Path, args: &[&str]) -> Option<(bool, String)> {
    let mut full: Vec<&str> = Vec::with_capacity(args.len() + 2);
    full.push("-C");
    let repo_str = repo_dir.to_str()?;
    full.push(repo_str);
    full.extend_from_slice(args);
    let out = sys::run_capture("git", &full, None, None).ok()?;
    Some((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    ))
}

fn resolve_commit(repo_dir: &Path, rev: Option<&str>) -> Option<String> {
    let rev = rev?;
    if rev.is_empty() {
        return None;
    }
    let spec = format!("{rev}^{{commit}}");
    let (ok, stdout) = git_output(repo_dir, &["rev-parse", "--verify", "--quiet", &spec])?;
    if !ok {
        return None;
    }
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn short_sha(repo_dir: &Path, sha: &str) -> String {
    if let Some((ok, stdout)) = git_output(repo_dir, &["rev-parse", "--short", sha])
        && ok
    {
        let trimmed = stdout.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    sha.chars().take(7).collect()
}

fn is_ancestor(repo_dir: &Path, older: &str, newer: &str) -> bool {
    git_output(repo_dir, &["merge-base", "--is-ancestor", older, newer]).is_some_and(|(ok, _)| ok)
}

fn commits_in_range(repo_dir: &Path, lower: Option<&str>, upper: &str) -> Vec<String> {
    let out = if let Some(lower) = lower {
        if lower == upper {
            return Vec::new();
        }
        let range = format!("{lower}..{upper}");
        git_output(
            repo_dir,
            &["log", "-n100", "--no-merges", "--pretty=%s", &range],
        )
    } else {
        let parent_rev = format!("{upper}~1");
        if let Some(parent) = resolve_commit(repo_dir, Some(&parent_rev)) {
            let range = format!("{parent}..{upper}");
            git_output(
                repo_dir,
                &["log", "-n1", "--no-merges", "--pretty=%s", &range],
            )
        } else {
            git_output(repo_dir, &["log", "-n1", "--pretty=%s", upper])
        }
    };
    let Some((ok, stdout)) = out else {
        return Vec::new();
    };
    if !ok {
        return Vec::new();
    }
    stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

fn gh_json<T: for<'de> Deserialize<'de>>(path: &str) -> Option<T> {
    let out = sys::run_capture("gh", &["api", path], None, None).ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

fn fetch_releases(repo: &str) -> Vec<Release> {
    let mut page: Vec<Release> =
        gh_json(&format!("repos/{repo}/releases?per_page=100")).unwrap_or_default();
    let has_stable = page.iter().any(|r| !r.prerelease && !r.draft);
    if !has_stable
        && let Some(latest) = gh_json::<Release>(&format!("repos/{repo}/releases/latest"))
        && latest.tag_name.as_deref().is_some_and(|t| !t.is_empty())
    {
        page.push(latest);
    }
    page
}

fn fetch_appcast_version(release: &Release) -> Option<String> {
    let appcast = release
        .assets
        .iter()
        .find(|a| a.name.as_deref() == Some("appcast.xml"))?;

    if let Some(download_url) = appcast.browser_download_url.as_deref()
        && (download_url.starts_with("https://") || download_url.starts_with("http://"))
    {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .new_agent();
        if let Ok(mut resp) = agent.get(download_url).call()
            && let Ok(xml_text) = resp.body_mut().read_to_string()
            && let Some(version) = parse_sparkle_version(&xml_text)
        {
            return Some(version);
        }
    }

    if let Some(api_url) = appcast.url.as_deref()
        && api_url.starts_with("https://")
        && let Ok(out) = sys::run_capture(
            "gh",
            &["api", "-H", "Accept: application/octet-stream", api_url],
            None,
            None,
        )
        && out.status.success()
    {
        let xml_text = String::from_utf8_lossy(&out.stdout);
        return parse_sparkle_version(&xml_text);
    }

    None
}

fn parse_override_items(override_notes: &str) -> Vec<String> {
    let mut items = Vec::new();
    for raw in override_notes.lines() {
        let mut line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("- ") {
            line = rest.trim();
        }
        if !line.is_empty() {
            items.push(line.to_owned());
        }
    }
    items
}

fn html_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

fn build_sections(
    repo_dir: &Path,
    version: &str,
    build: &str,
    head: &str,
    releases: &[Release],
    override_notes: Option<&str>,
) -> Result<Vec<ReleaseSection>, String> {
    let head_sha = resolve_commit(repo_dir, Some(head))
        .ok_or_else(|| format!("Could not resolve commit: {head}"))?;
    let head_short = short_sha(repo_dir, &head_sha);

    let mut raw_betas: Vec<&Release> = Vec::new();
    let mut last_stable: Option<&Release> = None;

    for release in releases {
        if release.draft {
            continue;
        }
        let Some(tag) = release.tag_name.as_deref() else {
            continue;
        };
        if !tag.starts_with('v') {
            continue;
        }
        if release.prerelease {
            raw_betas.push(release);
        } else {
            last_stable = Some(release);
            break;
        }
    }

    let floor_sha = last_stable.and_then(|stable| {
        let candidate = resolve_commit(
            repo_dir,
            parse_built_from(stable.body.as_deref()).as_deref(),
        )?;
        if is_ancestor(repo_dir, &candidate, &head_sha) {
            Some(candidate)
        } else {
            None
        }
    });

    struct KeptBeta<'a> {
        release: &'a Release,
        sha: String,
        short_sha: String,
        build: Option<String>,
    }

    let mut kept_betas: Vec<KeptBeta<'_>> = Vec::new();
    let mut upper_sha = head_sha.clone();
    for release in raw_betas {
        let Some(sha) = resolve_commit(
            repo_dir,
            parse_built_from(release.body.as_deref()).as_deref(),
        ) else {
            continue;
        };
        if !is_ancestor(repo_dir, &sha, &upper_sha) {
            continue;
        }
        if let Some(floor) = floor_sha.as_deref()
            && !is_ancestor(repo_dir, floor, &sha)
        {
            continue;
        }
        let s_sha = short_sha(repo_dir, &sha);
        let build_num = parse_build_number(release.body.as_deref());
        upper_sha = sha.clone();
        kept_betas.push(KeptBeta {
            release,
            sha,
            short_sha: s_sha,
            build: build_num,
        });
    }

    let missing_indices: Vec<usize> = kept_betas
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| entry.build.is_none().then_some(idx))
        .collect();
    if !missing_indices.is_empty() {
        for chunk in missing_indices.chunks(8) {
            let fetched: Vec<(usize, Option<String>)> = thread::scope(|s| {
                let handles: Vec<_> = chunk
                    .iter()
                    .map(|&idx| {
                        let rel = kept_betas[idx].release;
                        s.spawn(move || (idx, fetch_appcast_version(rel)))
                    })
                    .collect();
                handles.into_iter().filter_map(|h| h.join().ok()).collect()
            });
            for (idx, fetched_build) in fetched {
                kept_betas[idx].build = fetched_build;
            }
        }
    }

    let mut chain: Vec<(String, Option<String>, String, String)> = vec![(
        version.to_owned(),
        Some(build.to_owned()),
        head_sha,
        head_short,
    )];
    for entry in kept_betas {
        let display_version = entry
            .release
            .tag_name
            .as_deref()
            .unwrap_or_default()
            .trim_start_matches('v')
            .to_owned();
        chain.push((display_version, entry.build, entry.sha, entry.short_sha));
    }

    let mut sections = Vec::with_capacity(chain.len());
    for (idx, (ver, build_num, sha, s_sha)) in chain.iter().enumerate() {
        let lower = if idx + 1 < chain.len() {
            Some(chain[idx + 1].2.as_str())
        } else {
            floor_sha.as_deref()
        };
        let mut items = if idx == 0
            && let Some(override_text) = override_notes
            && !override_text.trim().is_empty()
        {
            parse_override_items(override_text)
        } else {
            commits_in_range(repo_dir, lower, sha)
        };
        if items.is_empty() {
            items.push(format!("Rebuilt from {s_sha}"));
        }
        sections.push(ReleaseSection {
            version: ver.clone(),
            build: build_num.clone(),
            items,
        });
    }
    Ok(sections)
}

fn render_appcast_html(sections: &[ReleaseSection]) -> String {
    let mut parts = vec![STYLE_BLOCK.to_owned()];
    for section in sections {
        let version_attr = match section.build.as_deref() {
            Some(b) if !b.is_empty() => format!(" data-sparkle-version=\"{}\"", html_escape(b)),
            _ => String::new(),
        };
        let bullets = section
            .items
            .iter()
            .map(|item| format!("<li>{}</li>", html_escape(item)))
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(format!(
            "<section class=\"release\"{version_attr}>\n<h4>{}</h4>\n<ul>\n{bullets}\n</ul>\n</section>",
            html_escape(&section.version)
        ));
    }
    parts.join("\n") + "\n"
}

fn render_current_notes(sections: &[ReleaseSection], override_notes: Option<&str>) -> String {
    if let Some(text) = override_notes
        && !text.trim().is_empty()
    {
        return format!("{}\n", text.trim());
    }
    let Some(first) = sections.first() else {
        return "\n".to_owned();
    };
    first
        .items
        .iter()
        .map(|item| format!("- {item}"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

pub fn run(args: &[String]) -> Result<i32, String> {
    let mut version: Option<String> = None;
    let mut build: Option<String> = None;
    let mut head = "HEAD".to_owned();
    let mut repo_dir = ".".to_owned();
    let mut repo: Option<String> = None;
    let mut releases_json: Option<String> = None;
    let mut dry_run = false;
    let mut override_notes: Option<String> = None;
    let mut html_out: Option<String> = None;
    let mut notes_out: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let next = |idx: usize| -> Result<String, String> {
            args.get(idx + 1)
                .cloned()
                .ok_or_else(|| format!("beta-notes: {flag} requires a value"))
        };
        match flag {
            "--version" => {
                version = Some(next(i)?);
                i += 2;
            }
            "--build" => {
                build = Some(next(i)?);
                i += 2;
            }
            "--head" => {
                head = next(i)?;
                i += 2;
            }
            "--repo-dir" => {
                repo_dir = next(i)?;
                i += 2;
            }
            "--repo" => {
                repo = Some(next(i)?);
                i += 2;
            }
            "--releases-json" => {
                releases_json = Some(next(i)?);
                i += 2;
            }
            "--dry-run" => {
                dry_run = true;
                i += 1;
            }
            "--override-notes" => {
                override_notes = Some(next(i)?);
                i += 2;
            }
            "--html-out" => {
                html_out = Some(next(i)?);
                i += 2;
            }
            "--notes-out" => {
                notes_out = Some(next(i)?);
                i += 2;
            }
            other => return Err(format!("beta-notes: unknown argument {other}")),
        }
    }

    let version = version.ok_or_else(|| "beta-notes: --version is required".to_owned())?;
    let build = build.ok_or_else(|| "beta-notes: --build is required".to_owned())?;
    let html_out = html_out.ok_or_else(|| "beta-notes: --html-out is required".to_owned())?;
    let notes_out = notes_out.ok_or_else(|| "beta-notes: --notes-out is required".to_owned())?;
    let override_notes = override_notes.or_else(|| sys::env_var("CLAWBAN_RELEASE_NOTES"));

    let releases: Vec<Release> = if let Some(path) = releases_json {
        let raw = fs::read_to_string(&path).map_err(|e| format!("read {path}: {e}"))?;
        serde_json::from_str::<Vec<Release>>(&raw).unwrap_or_default()
    } else if !dry_run && let Some(repo_name) = repo.as_deref() {
        fetch_releases(repo_name)
    } else {
        Vec::new()
    };

    let sections = build_sections(
        Path::new(&repo_dir),
        &version,
        &build,
        &head,
        &releases,
        override_notes.as_deref(),
    )?;

    fs::write(&html_out, render_appcast_html(&sections))
        .map_err(|e| format!("write {html_out}: {e}"))?;
    fs::write(
        &notes_out,
        render_current_notes(&sections, override_notes.as_deref()),
    )
    .map_err(|e| format!("write {notes_out}: {e}"))?;
    Ok(0)
}
