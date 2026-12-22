//! Asking Claude where a setting is: what it is told and what its answer means.

use std::time::Duration;

use clawban_integrations::process::{Invocation, ProcessError, ProcessRunner, Tool};
use serde::Deserialize;

use super::catalog::Section;

const PATIENCE: Duration = Duration::from_secs(60);
/// Most sections of an answer that are shown.
const MOST: usize = 3;
/// Most letters of Claude's own complaint that are shown.
const LONGEST_COMPLAINT: usize = 160;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// Best first.
    pub sections: Vec<Section>,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AskError {
    #[error("The claude CLI isn't installed, so here is a plain search instead.")]
    NoClaude,
    #[error("Claude's answer wasn't readable. Here is a plain search instead.")]
    Unreadable,
    #[error("Couldn't ask Claude ({0}).")]
    Failed(String),
}

pub fn prompt(question: &str) -> String {
    let line = |s: Section| format!("- {}: {}. {}", s.id(), s.title(), s.blurb());
    let catalog = Section::ALL.map(line).join("\n");
    format!(
        "You help someone find a setting in Clawban, a kanban app for coding agents. These are the sections of its \
         Settings window:\n{catalog}\n\nTheir question: {question}\n\nReply with ONLY a JSON object: {{\"sections\": \
         [\"<id>\", ...], \"note\": \"<one or two short sentences saying what to change and where>\"}}.\nList at most \
         {MOST} ids from the list above, the best first. Use no other ids. If nothing fits, return an empty list and \
         say so in the note."
    )
}

/// Reads a reply, which may have words or a code fence around its JSON. Ids that don't exist are dropped.
pub fn parse(reply: &str) -> Option<Answer> {
    #[derive(Deserialize)]
    #[serde(default)]
    #[derive(Default)]
    struct Reply {
        sections: Vec<String>,
        note: String,
    }
    let json = reply.get(reply.find('{')?..=reply.rfind('}')?)?;
    let reply: Reply = serde_json::from_str(json).ok()?;
    let mut sections = Vec::new();
    for id in &reply.sections {
        let known = Section::ALL.into_iter().find(|s| s.id() == id);
        sections.extend(known.filter(|s| !sections.contains(s)));
    }
    sections.truncate(MOST);
    Some(Answer {
        sections,
        note: reply.note.trim().to_owned(),
    })
}

/// Runs the user's `claude`. Takes seconds.
pub fn ask(runner: &dyn ProcessRunner, question: &str) -> Result<Answer, AskError> {
    let args = ["-p", &prompt(question), "--model", "haiku"].map(str::to_owned);
    let run = Invocation::new(Tool::Claude, args).timeout(PATIENCE);
    let output = runner.run(&run).map_err(|why| match why {
        ProcessError::NotInstalled(_) => AskError::NoClaude,
        why => AskError::Failed(why.to_string()),
    })?;
    if !output.is_success() {
        let said = output.stderr_text();
        let said: String = said.trim().chars().take(LONGEST_COMPLAINT).collect();
        let status = || {
            output
                .status
                .map_or("a signal".to_owned(), |s| s.to_string())
        };
        return Err(AskError::Failed(if said.is_empty() {
            format!("claude exited with {}", status())
        } else {
            said
        }));
    }
    parse(&output.stdout_text()).ok_or(AskError::Unreadable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claudes_reply_is_read_even_wrapped_in_prose() {
        let reply = "Sure!\n```json\n{\"sections\": [\"links\", \"nope\", \"links\", \"t3\"], \"note\": \" Change it in \
                     Links. \"}\n```";
        let answer = parse(reply).unwrap();
        assert_eq!(answer.sections, [Section::Links, Section::T3]);
        assert_eq!(answer.note, "Change it in Links.");
        assert_eq!(parse("I don't know"), None);
        assert_eq!(parse("} no {"), None);
        assert_eq!(parse("{\"sections\": []}"), Some(Answer::default()));
        let all = Section::ALL.map(|s| format!("\"{}\"", s.id())).join(",");
        let many = parse(&format!("{{\"sections\": [{all}]}}")).unwrap();
        assert_eq!(many.sections.len(), MOST);
    }

    #[test]
    fn the_prompt_lists_every_section_and_the_question() {
        let prompt = prompt("where do PRs open?");
        assert!(prompt.contains("where do PRs open?"));
        for section in Section::ALL {
            let line = format!("- {}: {}", section.id(), section.title());
            assert!(prompt.contains(&line), "{section:?} is missing");
        }
    }
}
