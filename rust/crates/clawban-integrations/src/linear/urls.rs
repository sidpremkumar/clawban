//! Linear's web addresses, and which app opens them.

use url::Url;

/// Where the user wants Linear links to open.
// The saved setting is `clawban_store::settings::LinearTarget`, which this crate can't import; the engine maps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Donzo for a ticket it tracks, else the Linear app, else the browser.
    Donzo,
    /// The Linear app, else the browser.
    LinearApp,
    Browser,
}

impl Target {
    /// The one to use until the user picks.
    pub const fn default_for(donzo_installed: bool, linear_app_installed: bool) -> Self {
        if donzo_installed {
            Self::Donzo
        } else if linear_app_installed {
            Self::LinearApp
        } else {
            Self::Browser
        }
    }
}

/// `text` when it is an identifier like "ENG-123". Underscores are allowed as Linear's own search does.
pub(super) fn is_identifier(text: &str) -> bool {
    let Some((key, number)) = text.rsplit_once('-') else {
        return false;
    };
    key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.len() <= 10
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
}

/// The identifier in an issue's address.
pub fn identifier(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    if !matches!(url.host_str()?, "linear.app" | "www.linear.app") {
        return None;
    }
    let mut parts = url.path_segments()?.filter(|p| !p.is_empty()).skip(1);
    let id = parts.next().filter(|p| *p == "issue").and(parts.next())?;
    is_identifier(id).then(|| id.to_owned())
}

/// The address that opens the same page in the Linear app. `None` for one it can't show, such as the sign-in's consent
/// page, which Linear itself sends to the browser.
pub fn app_url(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let is_web = matches!(url.scheme(), "https" | "http");
    if !is_web || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let prefix = match url.host_str()? {
        "linear.app" | "www.linear.app" => {
            if url.path().trim_end_matches('/') == "/oauth/authorize" {
                return None;
            }
            ""
        }
        "linear.review" | "www.linear.review" => {
            let parts: Vec<_> = url.path_segments()?.filter(|p| !p.is_empty()).collect();
            let number = parts.get(3).filter(|_| parts[2] == "pull")?;
            if !number.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            "/review"
        }
        _ => return None,
    };
    let rest = &url[url::Position::BeforePath..];
    Some(format!("linear://linear.app{prefix}{rest}"))
}

/// Donzo's address for a task. Its ids look like `tsk:…`, and its own links leave the colon bare.
fn donzo_url(task: &str) -> String {
    let encoded: String = task
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => char::from(b).to_string(),
            b'-' | b'_' | b'.' | b'~' | b':' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("donzo://task/{encoded}")
}

/// The address to open for a Linear link. `donzo_task` looks an identifier up in Donzo; `has_app` tells whether an app
/// opens an address with a scheme of its own.
pub fn destination(
    identifier: Option<&str>,
    url: &str,
    target: Target,
    donzo_task: impl Fn(&str) -> Option<String>,
    has_app: impl Fn(&str) -> bool,
) -> String {
    let donzo = || {
        let task = identifier
            .filter(|_| target == Target::Donzo)
            .and_then(&donzo_task)?;
        Some(donzo_url(&task)).filter(|u| has_app(u))
    };
    let app = || {
        app_url(url)
            .filter(|_| target != Target::Browser)
            .filter(|u| has_app(u))
    };
    donzo().or_else(app).unwrap_or_else(|| url.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    // LinearOpenerTests
    #[test]
    fn identifier_from_issue_url() {
        let id = |url| identifier(url);
        let found = Some("PLA-1868".to_owned());
        assert_eq!(
            id("https://linear.app/acme/issue/PLA-1868/some-title"),
            found
        );
        assert_eq!(id("https://linear.app/acme/issue/PLA-1868"), found);
        assert_eq!(id("https://linear.app/acme/team/PLA/all"), None);
        assert_eq!(id("https://linear.app.evil.example/x/issue/PLA-1"), None);
        assert_eq!(id("https://github.com/a/b/issue/PLA-1"), None);
    }

    #[test]
    fn app_url_mapping() {
        for (web, app) in [
            (
                "linear.app/acme/issue/PLA-1868/some-title",
                "acme/issue/PLA-1868/some-title",
            ),
            (
                "linear.app/acme/issue/PLA-1868?foo=1#comment-2",
                "acme/issue/PLA-1868?foo=1#comment-2",
            ),
            (
                "www.linear.app/acme/project/trailhead-v2",
                "acme/project/trailhead-v2",
            ),
            ("linear.app/acme/team/PLA/all", "acme/team/PLA/all"),
            ("linear.app", ""),
            (
                "linear.review/acme/widgets/pull/42",
                "review/acme/widgets/pull/42",
            ),
            (
                "linear.review/acme/widgets/pull/42/files?diff=split#c1",
                "review/acme/widgets/pull/42/files?diff=split#c1",
            ),
        ] {
            assert_eq!(
                app_url(&format!("https://{web}")),
                Some(format!("linear://linear.app/{app}"))
            );
        }
        for other in [
            "https://linear.app/oauth/authorize?client_id=1",
            "https://mcp.linear.app/mcp",
            "https://api.linear.app/graphql",
            "https://linear.app.evil.example/x/issue/PLA-1",
            "https://user:pass@linear.app/v/issue/PLA-1",
            "https://linear.review/about",
            "https://github.com/acme/widgets/pull/42",
            "linear://linear.app/v/issue/PLA-1",
        ] {
            assert_eq!(app_url(other), None, "{other}");
        }
    }

    #[test]
    fn donzo_target_opens_the_task() {
        let task = |id: &str| (id == "PLA-1868").then(|| "tsk:abc 1".to_owned());
        let url = "https://linear.app/v/issue/PLA-1868";
        assert_eq!(
            destination(Some("PLA-1868"), url, Target::Donzo, task, |_| true),
            "donzo://task/tsk:abc%201"
        );
    }

    #[test]
    fn linear_app_target_and_fallbacks() {
        let url = "https://linear.app/v/issue/PLA-1";
        let app = "linear://linear.app/v/issue/PLA-1";
        let open = |target, task: Option<&str>, schemes: &[&str]| {
            let has_app = |u: &str| schemes.iter().any(|s| u.starts_with(s));
            let task = |_: &str| task.map(str::to_owned);
            destination(Some("PLA-1"), url, target, task, has_app)
        };
        assert_eq!(
            open(Target::LinearApp, Some("t"), &["linear", "donzo"]),
            app
        );
        assert_eq!(open(Target::LinearApp, None, &[]), url);
        // Donzo doesn't track it, or isn't installed: the Linear app.
        assert_eq!(open(Target::Donzo, None, &["donzo", "linear"]), app);
        assert_eq!(open(Target::Donzo, Some("t"), &["linear"]), app);
        assert_eq!(open(Target::Donzo, None, &["donzo"]), url);
        assert_eq!(open(Target::Donzo, Some("t"), &[]), url);
        assert_eq!(open(Target::Browser, Some("t"), &["donzo", "linear"]), url);
    }

    #[test]
    fn default_target_prefers_installed_app() {
        assert_eq!(Target::default_for(true, true), Target::Donzo);
        assert_eq!(Target::default_for(true, false), Target::Donzo);
        assert_eq!(Target::default_for(false, true), Target::LinearApp);
        assert_eq!(Target::default_for(false, false), Target::Browser);
    }
}
