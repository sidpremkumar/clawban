//! The skills and commands that the `/word` at the caret matches.

#[cfg(test)]
use std::cell::Cell;
use std::rc::Rc;

use clawban_integrations::t3::skills::{Skill, SkillKind, SkillSource, filter, slash_token};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons;
use clawban_kit::ui::icons::glyph;
use rune::{El, ScrollSpec, Tx, col, el, memo, row};

use super::state::NewSession;
use crate::shell::kept::{Kept, Made};
use crate::shell::state::AppState;

/// More than anyone scrolls through; typing narrows it down.
const MOST: usize = 60;
const TALLEST: f32 = 180.0;

/// Each with the key of its row.
type Matches = Vec<(Rc<str>, Skill)>;

/// What was found last, by what was typed and the skills there are.
#[derive(Default)]
pub struct Found {
    last: Kept<(String, Rc<[Skill]>), Matches>,
    /// How many rows were built.
    #[cfg(test)]
    pub built: Cell<usize>,
}

impl Found {
    /// How often something was looked for.
    #[cfg(test)]
    pub fn count(&self) -> u64 {
        self.last.count()
    }
}

impl NewSession {
    /// The `/word` being typed: where it starts and what follows the slash.
    fn slash(&self) -> Option<(usize, usize, String)> {
        let text = self.draft.markdown();
        let token = slash_token(&text, self.draft.caret())?;
        let is_closed = self.closed_slash == Some(token.range.start);
        (!is_closed).then(|| {
            let typed = token.range.len();
            (token.range.start, typed, token.query.to_owned())
        })
    }

    /// What the `/word` matches, unless that is nothing. It is only looked for again when the word or the skills change.
    pub(super) fn skill_matches(&self) -> Option<Made<Matches>> {
        let (_, _, query) = self.slash()?;
        let asked = (query, Rc::clone(&self.skills));
        let found = self.found.last.get(asked, |(query, skills)| {
            let found = filter(skills, query).into_iter().take(MOST).enumerate();
            let rows = found.map(|(at, skill)| (row_key(at).into(), skill.clone()));
            rows.collect()
        });
        (!found.is_empty()).then_some(found)
    }
}

impl AppState {
    pub(super) fn step_skill(&mut self, down: bool, tx: &mut Tx) -> bool {
        let new = self.new_session_mut();
        let Some(count) = new.skill_matches().map(|found| found.len()) else {
            return false;
        };
        let at = new.skill_at.min(count - 1);
        new.skill_at = if down {
            (at + 1) % count
        } else {
            (at + count - 1) % count
        };
        tx.scroll_into_view(row_key(new.skill_at));
        true
    }

    /// Puts a skill in the place of the `/word`: the one at `at`, else the one the arrows are on.
    pub(super) fn take_skill(&mut self, at: Option<usize>, tx: &mut Tx) -> bool {
        let new = self.new_session_mut();
        let Some(found) = new.skill_matches() else {
            return false;
        };
        let at = at.unwrap_or(new.skill_at).min(found.len() - 1);
        let name = &found[at].1.name;
        let Some((_, typed, _)) = new.slash() else {
            return false;
        };
        new.draft.complete(typed, &format!("/{name} "));
        new.skill_at = 0;
        tx.focus("composer", false);
        true
    }

    /// Closes the list for this `/word`; `false` when none is open.
    pub(super) fn close_skills(&mut self) -> bool {
        let new = self.new_session_mut();
        if new.skill_matches().is_none() {
            return false;
        }
        new.closed_slash = new.slash().map(|(start, _, _)| start);
        true
    }
}

fn row_key(at: usize) -> String {
    format!("skill-{at}")
}

pub fn list(look: &Made<Theme>, new: &NewSession) -> Option<El> {
    let theme = &**look;
    let found = new.skill_matches()?;
    let p = &theme.p;
    let picked = new.skill_at.min(found.len() - 1);
    let rows = found.iter().enumerate().map(|(at, (key, skill))| {
        let version = (found.revision, look.revision, at == picked);
        memo(key, version, || {
            #[cfg(test)]
            new.found.built.set(new.found.built.get() + 1);
            entry(theme, skill, at, at == picked)
        })
    });
    let rows = col().w_full().gap(1.0).padding(4.0).children(rows);
    let list = col()
        .key("skills")
        .role("listbox")
        .label("Skills and commands")
        .w_full()
        .max_h(theme.t.scaled(TALLEST))
        .scroll(ScrollSpec::default())
        .child(rows);
    Some(
        el().w_full()
            .shrink_by(0.0)
            .clip_rounded(radius::MD)
            .fill(p.card.color())
            .border(1.0, p.hairline_strong.color())
            .child(list),
    )
}

fn entry(theme: &Theme, skill: &Skill, at: usize, is_picked: bool) -> El {
    let p = &theme.p;
    let icon = match skill.kind {
        SkillKind::Skill => &icons::SPARKLES,
        SkillKind::Command => &icons::TERMINAL,
    };
    let from = match skill.source {
        SkillSource::User => None,
        SkillSource::Project => Some("project"),
        SkillSource::Plugin => Some("plugin"),
    };
    let row = row()
        .role("option")
        .label(format!("/{}, {}", skill.name, skill.description))
        .a11y_selected(is_picked)
        .w_full()
        .center_y()
        .gap(8.0)
        .px(8.0)
        .py(5.0)
        .radius(radius::SM)
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.take_skill(Some(at), tx);
        })
        .child(glyph(theme, icon, TypeRole::Meta, p.text_dim))
        .child(
            theme
                .text(format!("/{}", skill.name), TypeRole::Mono, p.text)
                .shrink_by(0.0),
        )
        .child(
            theme
                .text(skill.description.clone(), TypeRole::Meta, p.text_faint)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .children(from.map(|from| theme.text(from, TypeRole::Micro, p.text_faint)));
    if is_picked {
        row.fill(p.selection_fill.color())
    } else {
        row.hover_fill(p.card_hover.faded(0.65))
    }
}
