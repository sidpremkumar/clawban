//! The skills and commands that the `/word` at the caret matches.

use clawban_integrations::t3::skills::{Skill, SkillKind, SkillSource, filter, slash_token};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons;
use clawban_kit::ui::icons::glyph;
use rune::{El, ScrollSpec, Tx, col, el, row};

use super::state::NewSession;
use crate::shell::state::AppState;

/// More than anyone scrolls through; typing narrows it down.
const MOST: usize = 60;
const TALLEST: f32 = 180.0;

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

    pub(super) fn skill_matches(&self) -> Vec<&Skill> {
        let Some((_, _, query)) = self.slash() else {
            return Vec::new();
        };
        let mut found = filter(&self.skills, &query);
        found.truncate(MOST);
        found
    }
}

impl AppState {
    pub(super) fn step_skill(&mut self, down: bool, tx: &mut Tx) -> bool {
        let new = self.new_session_mut();
        let count = new.skill_matches().len();
        if count == 0 {
            return false;
        }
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
        let found = new.skill_matches();
        let Some(last) = found.len().checked_sub(1) else {
            return false;
        };
        let name = found[at.unwrap_or(new.skill_at).min(last)].name.clone();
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
        if new.skill_matches().is_empty() {
            return false;
        }
        new.closed_slash = new.slash().map(|(start, _, _)| start);
        true
    }
}

fn row_key(at: usize) -> String {
    format!("skill-{at}")
}

pub fn list(theme: &Theme, new: &NewSession) -> Option<El> {
    let found = new.skill_matches();
    if found.is_empty() {
        return None;
    }
    let p = &theme.p;
    let picked = new.skill_at.min(found.len() - 1);
    let rows = found.iter().enumerate().map(|(at, skill)| {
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
            .key(row_key(at))
            .role("option")
            .label(format!("/{}, {}", skill.name, skill.description))
            .a11y_selected(at == picked)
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
        if at == picked {
            row.fill(p.selection_fill.color())
        } else {
            row.hover_fill(p.card_hover.faded(0.65))
        }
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
