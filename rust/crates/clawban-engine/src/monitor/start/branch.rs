//! What the branch of a new agent is called.

use clawban_domain::card::Card;

/// How many names are tried before giving up.
pub const MAX_ATTEMPTS: u32 = 20;
/// Most characters of the title that go into the name.
const TITLE_LIMIT: usize = 40;

/// The card's own branch name. Linear links a branch to its issue when the name has the issue's id in it.
pub fn name_for(card: &Card) -> String {
    let mut slug = String::new();
    for c in card.title.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug = &slug[..slug.len().min(TITLE_LIMIT)];
    match card.linear_issue() {
        Some(issue) => format!("clawban/{}-{slug}", issue.identifier.to_lowercase()),
        None => {
            let id = card.id.to_string().to_lowercase();
            format!("clawban/{slug}-{}", id.get(..4).unwrap_or(&id))
        }
    }
}

/// The name to try the `attempt`th time: `branch` itself, then `branch-2`, `branch-3`.
pub fn attempt(branch: &str, attempt: u32) -> String {
    if attempt <= 1 {
        return branch.to_owned();
    }
    // The title is cut short, which can leave a dash at the end.
    format!("{}-{attempt}", branch.trim_matches('-'))
}
