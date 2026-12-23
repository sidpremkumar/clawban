//! T3 Code's themes as the kit draws them: the ones the user made there, and the one that is on.

use clawban_integrations::theme_sync::{Appearance as Side, Colors, CustomTheme, Mode, T3Theme};
use clawban_kit::theme::{
    self, Appearance, AppearanceMode, ThemeColors, ThemeDefinition, normalize_id,
};

fn colors(colors: &Colors) -> ThemeColors {
    let pairs = colors.iter();
    pairs
        .map(|(role, css)| (role.clone().into(), css.clone().into()))
        .collect()
}

pub fn custom(theme: &CustomTheme) -> ThemeDefinition {
    ThemeDefinition {
        id: theme.id.clone().into(),
        name: theme.name.clone().into(),
        default_appearance: match theme.appearance {
            Side::Light => Appearance::Light,
            Side::Dark => Appearance::Dark,
        },
        light: theme.light.as_ref().map(colors),
        dark: theme.dark.as_ref().map(colors),
        is_custom: true,
    }
}

/// The theme with this id: one the user made, else one of T3 Code's.
pub fn find(t3: Option<&T3Theme>, id: &str) -> Option<ThemeDefinition> {
    let today = normalize_id(id);
    let mut made = t3.into_iter().flat_map(|t3| &t3.custom);
    made.find(|theme| theme.id == id || theme.id == today)
        .map(custom)
        .or_else(|| ThemeDefinition::find(id))
}

/// What T3 Code looks like now, and whether that is light or dark. A theme picked for just the one comes first.
pub fn followed(t3: &T3Theme, system_dark: bool) -> (ThemeDefinition, Appearance) {
    let mode = match t3.mode {
        Mode::System => AppearanceMode::System,
        Mode::Light => AppearanceMode::Light,
        Mode::Dark => AppearanceMode::Dark,
    };
    let preferred = mode.resolve(system_dark);
    let half = match preferred {
        Appearance::Light => &t3.light,
        Appearance::Dark => &t3.dark,
    };
    let half = half.as_deref().and_then(|id| find(Some(t3), id));
    if let Some(half) = half.filter(|half| half.supports(preferred)) {
        return (half, preferred);
    }
    let whole = find(Some(t3), t3.id.as_deref().unwrap_or(theme::DEFAULT_ID));
    let whole = whole
        .or_else(|| ThemeDefinition::find(theme::DEFAULT_ID))
        .unwrap_or_else(|| ThemeDefinition::built_in().swap_remove(0));
    let appearance = whole.resolved_appearance(preferred);
    (whole, appearance)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// T3 Code with a theme the user made, which has colours for the dark only.
    pub fn mine() -> T3Theme {
        let colors = [("canvas", "#102030"), ("accent", "#ff00aa")];
        let colors = colors.map(|(role, css)| (role.to_owned(), css.to_owned()));
        T3Theme {
            id: Some("mine".to_owned()),
            custom: vec![CustomTheme {
                id: "mine".to_owned(),
                name: "My Theme".to_owned(),
                appearance: Side::Dark,
                light: None,
                dark: Some(colors.into()),
            }],
            ..T3Theme::default()
        }
    }

    #[test]
    fn a_theme_the_user_made_keeps_the_side_it_has() {
        for system_dark in [false, true] {
            let (theme, appearance) = followed(&mine(), system_dark);
            assert_eq!((&*theme.name, appearance), ("My Theme", Appearance::Dark));
            assert!(theme.is_custom);
        }
    }

    #[test]
    fn a_theme_picked_for_one_side_comes_before_the_whole() {
        let t3 = T3Theme {
            id: Some("iris".to_owned()),
            light: Some("t3-grove".to_owned()),
            // It has no dark side, so it can't be the dark half.
            dark: Some("gone".to_owned()),
            ..mine()
        };
        let (light, _) = followed(&t3, false);
        let (dark, _) = followed(&t3, true);
        assert_eq!((&*light.id, &*dark.id), ("grove", "iris"));
        let always_light = T3Theme {
            mode: Mode::Light,
            ..t3
        };
        assert_eq!(followed(&always_light, true).1, Appearance::Light);
    }

    #[test]
    fn a_theme_that_is_gone_is_t3s_own() {
        let t3 = T3Theme {
            id: Some("gone".to_owned()),
            ..T3Theme::default()
        };
        assert_eq!(followed(&t3, true).0.id, theme::DEFAULT_ID);
        assert_eq!(find(None, "mine"), None);
    }
}
