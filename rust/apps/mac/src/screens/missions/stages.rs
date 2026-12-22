//! A plan's stages, in waves: what each builds on and what it may write.

use clawban_domain::mission::Mission;
use clawban_domain::mission::dag;
use clawban_domain::mission::plan::MissionStage;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{BOLD, TypeRole};
use clawban_kit::ui::icons;
use rune::{El, col, el, row};

use super::parts::{Tone, code, code_frame, small_glyph, tag};

/// Write scopes shown before "+2".
const SCOPES: usize = 2;
/// A longer one loses its middle.
const LONG_SCOPE: usize = 34;

/// The stages under each wave's heading. `line` draws one, and is told its wave when the plan says what builds on what.
pub fn waves(
    theme: &Theme,
    mission: &Mission,
    gap: f32,
    mut line: impl FnMut(usize, &MissionStage, Option<usize>) -> El,
) -> El {
    let stages = &mission.stages;
    let is_parallel = dag::has_parallel_waves(stages);
    let has_dag = dag::has_metadata(stages);
    let groups = dag::waves(stages).into_iter().map(|wave| {
        let heading = is_parallel.then(|| heading(theme, wave.number, wave.stages.len()));
        let rows = wave.stages.iter().filter_map(|at| {
            let stage = stages.get(*at)?;
            let row = line(*at, stage, has_dag.then_some(wave.number));
            Some(row.key(format!("stage-{}", stage.id)).help(&stage.brief))
        });
        col().w_full().gap(gap).children(heading).children(rows)
    });
    col()
        .w_full()
        .gap(if is_parallel { 8.0 } else { gap })
        .children(groups)
}

/// "Wave 2 | 2 parallel ————".
fn heading(theme: &Theme, wave: usize, count: usize) -> El {
    let p = &theme.p;
    let style = theme.t.font_weight(TypeRole::Micro, BOLD);
    let several = (count > 1).then(|| {
        tag(theme, format!("{count} parallel"), Tone::green(theme))
            .px(5.0)
            .py(1.0)
    });
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(theme.styled(format!("Wave {wave}"), style, p.text_dim))
        .children(several)
        .child(el().grow(1.0).h(1.0).fill(p.hairline.color()).a11y_hidden())
}

/// "W2".
pub fn wave_badge(theme: &Theme, wave: usize) -> El {
    code(theme, format!("W{wave}"), theme.p.text_dim)
}

pub fn size_badge(theme: &Theme, stage: &MissionStage) -> Option<El> {
    let size = stage.size?;
    Some(code(theme, size.as_str(), theme.p.text_faint))
}

/// How far what stands under a stage's title is moved in, to stand under the title.
pub const fn inset(wave: Option<usize>) -> f32 {
    if wave.is_some() { 56.0 } else { 30.0 }
}

/// "↳ S1, S2" and the files the stage may write.
pub fn dependencies(
    theme: &Theme,
    mission: &Mission,
    at: usize,
    stage: &MissionStage,
    wave: Option<usize>,
) -> Option<El> {
    let p = &theme.p;
    let on = dag::dependency_tags(&mission.stages, at).join(", ");
    let scopes = stage.scopes();
    if on.is_empty() && scopes.is_empty() {
        return None;
    }
    let depends = (!on.is_empty()).then(|| {
        let amber = Tone::amber(theme);
        let help = format!("Depends on: {on}");
        code_frame()
            .fill(amber.fill.faded(if p.dark { 0.12 } else { 0.09 }))
            .role("note")
            .label(help.clone())
            .help(help)
            .child(small_glyph(theme, &icons::ARROW_TURN_DOWN_RIGHT, amber.ink))
            .child(theme.text(on, TypeRole::Mono, amber.ink))
    });
    let shown = scopes.iter().take(SCOPES).map(|scope| {
        code(theme, short_scope(scope), p.text_dim)
            .shrink()
            .min_w(0.0)
            .help(format!("Write scope: {scope}"))
    });
    let more = scopes.len().saturating_sub(SCOPES);
    let more = (more > 0).then(|| {
        let all = scopes.join("\n");
        code(theme, format!("+{more}"), p.text_faint).help(format!("All write scopes:\n{all}"))
    });
    Some(
        row()
            .w_full()
            .flex_wrap()
            .gap(4.0)
            .pl(inset(wave))
            .children(depends)
            .children(shown)
            .children(more),
    )
}

/// "Sources/Share/Sh…eLinkStore.swift".
fn short_scope(scope: &str) -> String {
    let count = scope.chars().count();
    if count <= LONG_SCOPE {
        return scope.to_owned();
    }
    let head: String = scope.chars().take(16).collect();
    let tail: String = scope.chars().skip(count - 15).collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_scope_keeps_its_ends() {
        assert_eq!(short_scope("Sources/A.swift"), "Sources/A.swift");
        let short = short_scope("Sources/Share/Links/ShareLinkStoreAndMore.swift");
        assert_eq!(short, "Sources/Share/Li…reAndMore.swift");
        assert_eq!(short.chars().count(), 32);
    }
}
