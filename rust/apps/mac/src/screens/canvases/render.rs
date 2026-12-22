//! Pictures of canvases, for the agents that draw them: the engine's [`CanvasRenderer`], with a page off-screen.

use std::sync::{Arc, Mutex, PoisonError};

use clawban_engine::ports::{
    CanvasPicture, CanvasRenderer, CanvasTheme, DrawnCanvas, Lookups, PortError,
};
use clawban_kit::theme::Palette;
use clawban_kit::webview::{Drawing, SnapshotSize, draw};

use super::query;

/// The app's colours, for a picture asked for from another thread.
static APP: Mutex<Option<Palette>> = Mutex::new(None);

/// Notes the colours the app has now.
pub fn note_palette(palette: &Palette) {
    let mut app = APP.lock().unwrap_or_else(PoisonError::into_inner);
    if app.as_ref() != Some(palette) {
        *app = Some(palette.clone());
    }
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
        let app = APP.lock().unwrap_or_else(PoisonError::into_inner).clone();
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
    use super::*;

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
}
