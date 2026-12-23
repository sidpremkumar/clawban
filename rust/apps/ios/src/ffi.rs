//! C functions the Xcode target calls. One of the three modules where `unsafe` is allowed; every block needs a
//! `// SAFETY:` comment. Declared in `include/ClawbanRune.h`; everything here is for the main thread.
#![cfg(target_os = "ios")]
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::rc::Rc;

use rune::machine::Attempt;
use rune::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rune::{AppHandle, NativeView};

use crate::app::{App, launch};
use crate::state::canvas::CanvasEvent;

/// Loads `html` into a web view in `container`, a `UIView *`, and answers with `clawban_ios_canvas_ended`. Both
/// pointers are only good during the call.
type ShowCanvas = extern "C" fn(container: *mut c_void, html: *const c_char, attempt: u32);

thread_local! {
    /// The app on screen, for what the shell reports.
    static RUNNING: RefCell<Option<AppHandle<App>>> = const { RefCell::new(None) };
}

/// Creates the app's view: a `UIView *` the caller owns (+1 retained). `RuneHostView` takes the reference over; nothing
/// else should call this. `shot` and `board` say where to open, and may be null.
///
/// # Safety
/// `shot` and `board` are null or C strings, and good during the call.
// SAFETY: the symbol is prefixed, so nothing else in the app defines it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn clawban_ios_create_view(
    shot: *const c_char,
    board: *const c_char,
    show: ShowCanvas,
) -> *mut c_void {
    // SAFETY: the caller promises both are null or C strings.
    let (shot, board) = unsafe { (read(shot), read(board)) };
    let host = move |slot: &NativeView, html: &str, attempt| show_canvas(show, slot, html, attempt);
    let app = launch(Rc::new(host), shot.as_deref(), board.as_deref());
    RUNNING.with_borrow_mut(|running| *running = Some(app.handle()));
    rune::ios::view_app(app)
}

/// What became of a canvas's page: null when it is there, or else why it isn't.
///
/// # Safety
/// `error` is null or a C string, and good during the call.
// SAFETY: the symbol is prefixed, so nothing else in the app defines it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn clawban_ios_canvas_ended(attempt: u32, error: *const c_char) {
    let attempt = Attempt(attempt);
    // SAFETY: the caller promises it is null or a C string.
    let event = match unsafe { read(error) } {
        Some(reason) => CanvasEvent::Failed(attempt, reason),
        None => CanvasEvent::Finished(attempt),
    };
    RUNNING.with_borrow(|running| {
        if let Some(app) = running {
            app.update(move |app, _| app.canvas_event(event));
        }
    });
}

/// # Safety
/// `text` is null or a C string.
unsafe fn read(text: *const c_char) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: not null, so a C string, as the caller promises.
    let text = unsafe { CStr::from_ptr(text) };
    Some(text.to_string_lossy().into_owned())
}

fn show_canvas(
    show: ShowCanvas,
    slot: &NativeView,
    html: &str,
    attempt: Attempt,
) -> Result<(), String> {
    let handle = slot.window_handle().map_err(|error| error.to_string())?;
    let RawWindowHandle::UiKit(view) = handle.as_raw() else {
        return Err("There is no view to show it in.".into());
    };
    let html = CString::new(html).map_err(|error| error.to_string())?;
    show(view.ui_view.as_ptr(), html.as_ptr(), attempt.0);
    Ok(())
}
