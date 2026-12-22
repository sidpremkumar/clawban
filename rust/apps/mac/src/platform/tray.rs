//! The menu bar item: how many cards wait on the user, and a click that opens its popover.

use rune::{AppHandle, Tray, TrayError, TrayEvent, TrayIcon, TraySpec};

/// Twice the height of the menu bar's icons, for sharp edges.
const PIXELS: u32 = 44;

/// Shows the item. `clicked` gets its place on the screen: left, top, width and height.
pub fn show<S: 'static>(
    handle: &AppHandle<S>,
    clicked: fn(&mut S, &mut rune::Tx),
) -> Result<Tray, TrayError> {
    let handle = handle.clone();
    let spec = TraySpec::new("clawban", "Clawban", icon(false)).tooltip("Clawban");
    Tray::new(spec, move |event| {
        if matches!(event, TrayEvent::Activate { .. }) {
            handle.update(clicked);
        }
    })
}

/// The middle of the item's lower edge, in points from the top left of the first screen.
pub fn below(tray: &Tray) -> Option<(f64, f64)> {
    let [x, y, width, height] = tray.rect()?.map(f64::from);
    let (x, y) = (x + width / 2.0, y + height);
    // Rune gives pixels of the screen the item is on.
    let screens = rune::displays();
    let screen = screens.iter().find(|screen| {
        let left = f64::from(screen.position.0);
        (left..left + f64::from(screen.size.0)).contains(&x)
    });
    let scale = screen.map_or(2.0, |screen| screen.scale);
    Some((x / scale, y / scale))
}

/// Says how many cards wait on the user, here and in the item's VoiceOver label.
pub fn say(tray: &Tray, waiting: usize) {
    // An item that keeps its last icon still has the count.
    let _ = tray.set_icon(icon(waiting > 0));
    let count = if waiting > 0 {
        waiting.to_string()
    } else {
        String::new()
    };
    tray.set_title(&count);
    tray.set_accessibility_label(label(waiting));
}

/// What VoiceOver says for the item.
pub fn label(waiting: usize) -> String {
    match waiting {
        0 => "Clawban".to_owned(),
        1 => "Clawban, 1 card needs you".to_owned(),
        n => format!("Clawban, {n} cards need you"),
    }
}

/// A small board of three columns: outlines, or filled when a card waits on the user. macOS tints it for the menu bar.
fn icon(is_filled: bool) -> TrayIcon {
    /// Left, top, right and bottom of each column, in pixels.
    const COLUMNS: [(u32, u32, u32, u32); 3] = [(4, 8, 15, 36), (17, 8, 28, 26), (30, 8, 41, 31)];
    const LINE: u32 = 3;
    let is_drawn = |x: u32, y: u32| {
        COLUMNS.iter().any(|&(left, top, right, bottom)| {
            let is_inside = (left..right).contains(&x) && (top..bottom).contains(&y);
            let is_within = (left + LINE..right - LINE).contains(&x)
                && (top + LINE..bottom - LINE).contains(&y);
            let is_corner = (x == left || x == right - 1) && (y == top || y == bottom - 1);
            is_inside && !is_corner && (is_filled || !is_within)
        })
    };
    let pixels = (0..PIXELS)
        .flat_map(|y| (0..PIXELS).map(move |x| (x, y)))
        .flat_map(|(x, y)| [0, 0, 0, if is_drawn(x, y) { 255 } else { 0 }])
        .collect();
    TrayIcon::rgba(PIXELS, PIXELS, pixels).template(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voiceover_says_how_many_cards_wait() {
        let said = [0, 1, 4].map(label);
        assert_eq!(
            said,
            [
                "Clawban",
                "Clawban, 1 card needs you",
                "Clawban, 4 cards need you"
            ]
        );
    }
}
