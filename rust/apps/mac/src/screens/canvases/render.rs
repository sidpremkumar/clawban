//! Pictures of canvases, for the agents that draw them: the engine's [`CanvasRenderer`], with a page off-screen.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use clawban_engine::ports::{
    CanvasPicture, CanvasRenderer, CanvasTheme, DrawnCanvas, Lookups, PortError,
};
use clawban_kit::theme::Palette;
use clawban_kit::webview::{Drawing, SnapshotSize, draw};

use super::query;

/// The app's colours, for a picture asked for from another thread.
#[cfg(not(test))]
static APP: Mutex<Option<Palette>> = Mutex::new(None);

// Each test has an app of its own.
#[cfg(test)]
thread_local! {
    static APP: &'static Mutex<Option<Palette>> = Box::leak(Box::default());
}

fn app_palette() -> MutexGuard<'static, Option<Palette>> {
    #[cfg(test)]
    let app = APP.with(|app| *app);
    #[cfg(not(test))]
    let app = &APP;
    app.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Notes the colours the app has now. `AppState::theme` does, whenever it makes a theme.
pub fn note_palette(palette: &Palette) {
    *app_palette() = Some(palette.clone());
}

/// The colours a picture is drawn in. `app` is the app's, once it has any.
fn palette(theme: CanvasTheme, app: Option<Palette>) -> Palette {
    let app = app.unwrap_or(Palette::CLASSIC);
    match theme {
        CanvasTheme::App => app,
        CanvasTheme::Dark if app.dark => app,
        CanvasTheme::Dark => Palette::CLASSIC,
        CanvasTheme::Light => Palette::LIGHT,
    }
}

pub struct OffScreen {
    lookups: Arc<dyn Lookups>,
}

impl OffScreen {
    pub fn new(lookups: Arc<dyn Lookups>) -> Self {
        Self { lookups }
    }
}

impl CanvasRenderer for OffScreen {
    fn png(&self, picture: &CanvasPicture) -> Result<DrawnCanvas, PortError> {
        let app = app_palette().clone();
        let drawing = Drawing {
            html: picture.html.clone(),
            palette: palette(picture.theme, app),
            board: picture.board_json.clone(),
            size: SnapshotSize {
                width: picture.width,
                height: None,
                scale: picture.scale,
                selector: picture.selector.clone(),
                max_height: CanvasPicture::MAX_HEIGHT,
            },
        };
        let (queries, lookups) = (picture.queries.clone(), Arc::clone(&self.lookups));
        let answers = move |name: &str, range: &str| query::run(&queries, (name, range), &*lookups);
        let drawn = draw(drawing, Arc::new(answers)).map_err(|why| PortError(why.to_string()))?;
        Ok(DrawnCanvas {
            png: drawn.png,
            width: drawn.width,
            height: drawn.height,
            pixel_width: drawn.width * picture.scale,
            pixel_height: drawn.height * picture.scale,
            truncated: drawn.truncated,
        })
    }
}

#[cfg(test)]
mod tests {
    use clawban_engine::command::SettingsCommand;
    use clawban_store::settings::{Appearance, AppearanceMode};

    use super::*;
    use crate::testing::Rig;

    #[test]
    fn a_dark_picture_keeps_the_apps_dark_theme_and_a_light_one_is_light() {
        let own = Palette {
            id: "own".into(),
            ..Palette::CLASSIC
        };
        let light = Palette {
            id: "paper".into(),
            ..Palette::LIGHT
        };
        let id = |theme, app: &Palette| palette(theme, Some(app.clone())).id;
        assert_eq!(id(CanvasTheme::App, &own), "own");
        assert_eq!(id(CanvasTheme::Dark, &own), "own");
        assert_eq!(id(CanvasTheme::Light, &own), Palette::LIGHT.id);
        assert_eq!(id(CanvasTheme::App, &light), "paper");
        assert_eq!(id(CanvasTheme::Dark, &light), Palette::CLASSIC.id);
        assert_eq!(palette(CanvasTheme::App, None).id, Palette::CLASSIC.id);
    }

    #[test]
    fn a_picture_has_the_apps_colours_from_the_start_and_after_each_change() {
        let mut rig = Rig::new();
        rig.frames();
        let noted = || app_palette().clone();
        assert_eq!(noted().as_ref(), Some(&rig.app().theme().p));
        rig.update(|app, tx| {
            let look = Appearance {
                theme: "iris".to_owned(),
                mode: AppearanceMode::System,
                ..app.settings().appearance.clone()
            };
            app.apply(SettingsCommand::Appearance(Box::new(look)), tx);
        });
        for is_dark in [false, true, false] {
            rig.app().note_system_dark(is_dark);
            let shown = rig.app().theme().p.clone();
            assert_eq!((shown.dark, noted()), (is_dark, Some(shown)));
        }
    }
}
