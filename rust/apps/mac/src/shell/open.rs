//! Where things open that Clawban doesn't show itself: a pull request, and an agent in the app it runs in.

use clawban_domain::agent_runtime::{RexAgentRef, RuntimeError, RuntimeKind, RuntimeRegistry};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::ThreadId;
use clawban_domain::pr::link::PrLink;
use clawban_engine::ports::{Openable, Opener};
use clawban_integrations::linear::urls;
use clawban_store::settings::{LinearTarget, Links, PrTarget};
use url::Url;

/// T3 Code's desktop app. It takes `https://app.t3.codes/…` links, which a browser would bounce through a page.
pub const T3_APP: &str = "com.t3tools.t3code";

/// What the user hears when a link isn't opened.
pub const NOT_WEB: &str = "That link isn't a web address, so Clawban didn't open it";

/// Whether a link from outside Clawban (a message, a ticket, a pull request, a page) may go to another app: only a web
/// address may. Any other kind could start something the user doesn't expect.
pub fn is_web(link: &str) -> bool {
    clawban_integrations::t3::requests::web_page(link).is_some()
}

/// Whether a link leads to T3 Code's web app, whose pages its desktop app shows too.
pub fn is_t3(link: &str) -> bool {
    let host = Url::parse(link).ok().filter(|_| is_web(link));
    let host = host.as_ref().and_then(Url::host_str).unwrap_or_default();
    host == "t3.codes" || host.ends_with(".t3.codes")
}

/// Whether an app takes a link of this scheme.
pub type HasHandler<'a> = &'a dyn Fn(&str) -> bool;

/// The pull request's review page in Linear; `None` when `url` is no GitHub pull request.
pub fn linear_review(url: &str) -> Option<String> {
    let PrLink {
        owner,
        repo,
        number,
    } = PrLink::parse(url)?;
    Some(format!(
        "https://linear.review/{owner}/{repo}/pull/{number}"
    ))
}

/// Where pull requests open until the user picks.
pub const fn default_pr_target(linear_app_installed: bool) -> PrTarget {
    if linear_app_installed {
        PrTarget::LinearApp
    } else {
        PrTarget::Browser
    }
}

/// `{owner}`, `{repo}`, `{number}` and `{url}` filled in. The link goes in with everything but letters and digits escaped,
/// so it can stand in a query.
fn fill(template: &str, url: &str, pr: &PrLink) -> String {
    let escaped: String = url
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    template
        .replace("{owner}", &pr.owner)
        .replace("{repo}", &pr.repo)
        .replace("{number}", &pr.number.to_string())
        .replace("{url}", &escaped)
}

/// What to open for a pull request: `url` itself when it is none, or nothing takes the link it maps to.
pub fn pull_request(
    url: &str,
    target: PrTarget,
    template: &str,
    has_handler: HasHandler<'_>,
) -> String {
    let mapped = PrLink::parse(url).and_then(|pr| match target {
        PrTarget::Browser => None,
        PrTarget::LinearApp => urls::app_url(&linear_review(url)?),
        PrTarget::DonzoCode => Some(format!(
            "donzo-code://pr/{}/{}/{}",
            pr.owner, pr.repo, pr.number
        )),
        PrTarget::Custom => {
            let template = Some(template.trim()).filter(|t| !t.is_empty())?;
            let filled = fill(template, url, &pr);
            Url::parse(&filled).is_ok().then_some(filled)
        }
    });
    mapped
        .filter(|link| has_handler(link))
        .unwrap_or_else(|| url.to_owned())
}

/// The same by the user's settings.
pub fn pull_request_for(url: &str, links: &Links, has_handler: HasHandler<'_>) -> String {
    let target = links
        .pull_requests
        .unwrap_or_else(|| default_pr_target(has_handler("linear://linear.app")));
    pull_request(url, target, &links.pull_request_template, has_handler)
}

/// Where "Open in Linear" goes for a pull request: Linear's app when it is there and the user didn't choose the browser,
/// else its review page. `url` itself when it is no GitHub pull request.
pub fn pull_request_in_linear(
    url: &str,
    target: urls::Target,
    has_handler: HasHandler<'_>,
) -> String {
    match linear_review(url) {
        Some(review) => urls::destination(None, &review, target, |_| None, has_handler),
        None => url.to_owned(),
    }
}

/// Where Linear links go by the user's settings.
pub fn linear_target(links: &Links, has_handler: HasHandler<'_>) -> urls::Target {
    match links.linear {
        Some(LinearTarget::Donzo) => urls::Target::Donzo,
        Some(LinearTarget::LinearApp) => urls::Target::LinearApp,
        Some(LinearTarget::Browser) => urls::Target::Browser,
        None => urls::Target::default_for(
            has_handler("donzo://task/x"),
            has_handler("linear://linear.app"),
        ),
    }
}

/// Whether the agent can be opened in the app it runs in.
pub fn can_open(agent: &CardAgent) -> bool {
    match agent.effective_runtime() {
        RuntimeKind::T3 => agent.link.as_ref().is_some_and(|link| !link.is_empty()),
        RuntimeKind::Rex => agent.rex.is_some(),
    }
}

/// "Open in T3", "Open in Rex".
pub const fn label(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::T3 => "Open in T3",
        RuntimeKind::Rex => "Open in Rex",
    }
}

/// Opens an agent's thread or pane in the app it runs in. Waits for that app, so call it off the UI thread. The answer is
/// something the user should know, if there is anything.
pub fn agent(agent: &CardAgent, runtimes: &RuntimeRegistry, opener: &dyn Opener) -> Option<String> {
    match agent.effective_runtime() {
        RuntimeKind::T3 => t3_link(agent.link.as_deref()?, opener),
        RuntimeKind::Rex if agent.rex.is_none() => {
            Some("Missing Rex session coordinates for this agent.".to_owned())
        }
        RuntimeKind::Rex => match runtimes.get(RuntimeKind::Rex) {
            Ok(rex) => rex.focus(agent).unwrap_or_else(|why| Some(why.to_string())),
            Err(RuntimeError::Unavailable(_)) => Some("Rex runtime is not enabled.".to_owned()),
            Err(why) => Some(why.to_string()),
        },
    }
}

/// The same for a board's captain or minion, whose `rex` and `link` stand on the board.
pub fn coordinator(
    runtime: RuntimeKind,
    link: Option<&str>,
    rex: Option<&RexAgentRef>,
    runtimes: &RuntimeRegistry,
    opener: &dyn Opener,
) -> Option<String> {
    match (runtime, rex) {
        (RuntimeKind::T3, _) => t3_link(link?, opener),
        (RuntimeKind::Rex, None) => {
            Some("Missing Rex session coordinates for this captain.".to_owned())
        }
        (RuntimeKind::Rex, Some(rex)) => {
            let pane = CardAgent {
                runtime: Some(RuntimeKind::Rex),
                rex: Some(rex.clone()),
                ..CardAgent::new(
                    ThreadId::new(format!("rex:{}", rex.block_id)),
                    AgentStatus::Unknown,
                    clawban_domain::time::Timestamp::from_unix(0),
                )
            };
            self::agent(&pane, runtimes, opener)
        }
    }
}

/// Opens a page of T3 in its app, or in the browser when that isn't here.
pub fn t3_link(link: &str, opener: &dyn Opener) -> Option<String> {
    if link.is_empty() {
        return None;
    }
    if !is_web(link) {
        return Some(NOT_WEB.to_owned());
    }
    let in_app = Openable::App {
        bundle_id: T3_APP.to_owned(),
        url: Some(link.to_owned()),
    };
    let opened = if opener.has_app(T3_APP) {
        opener.open(&in_app)
    } else {
        Ok(())
    };
    if opener.has_app(T3_APP) && opened.is_ok() {
        return None;
    }
    let in_browser = opener.open(&Openable::Url(link.to_owned()));
    in_browser.err().map(|why| why.to_string())
}
