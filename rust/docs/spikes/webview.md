# Web view spike (S3)

**Verdict: go.** Canvases and sketches can stay HTML in a `WKWebView` inside a Rune window. Host it **under** Rune's
drawing, not above it. Two gaps need work in the canvases stage: a click on the page doesn't close an open popover, and
the wheel stops at the page's end inside a Rune scroller. Neither blocks the port.

The code is `crates/clawban-kit/src/webview/`. To try it: `cargo run -p clawban-workbench`, then "Web view spike".

## What works

- **The same page.** `canvas_html.rs` wraps a canvas byte for byte as `CanvasHTML.swift` does. The HTML both apps make
  from the sample canvas was compared in the classic and light themes, as was the picker script. The JavaScript and CSS
  are the Swift app's own, copied into `webview/assets/`.
- **Messages both ways.** `push_board` updates the page live, `evaluate_then` reads a typed value back, and page messages
  arrive as Rust enums through `AppHandle::update`.
- **Pictures.** `snapshot_png` loads the page into its own off-screen window and matches the Swift renderer's picture in
  size and look. It takes about a second and calls back when done, so nothing waits on the main thread.
- **Lockdown.** The network is blocked by the page policy, only the app's own load can navigate, new windows are refused,
  and a message from any frame but the main one is ignored and reported.

## Results

macOS 26.5, Rune 414027f1. "Above" is `El::native_view`, "under" is `El::native_view_under`.

| Case | Above | Under |
| --- | --- | --- |
| Popover over the web view | Drawn over it, its buttons work. **A click on the page doesn't close it, nor does Esc once the page has the keyboard** | Same |
| Toast over it | Drawn over it, its close button works | Same |
| Modal covering it | Modal is right, **the canvas disappears behind it** until it closes | Modal is right, canvas stays, dimmed and inert |
| Window resize | Page follows and lays out again | Same |
| Scroll inside the page | Works | Works |
| Scroll of the Rune container holding it | Moves and clips correctly. **At the end of the page the wheel stops; it isn't passed to the container** | Not run |
| Text selection and copy | Selection works, ⌘C copies | Same, and Edit → Copy too |
| Tab in and out | Into the page and back out to Rune | Same, with ⇧Tab too |
| Dark/light theme switch | Page reloads in the new theme, scroll position is lost | Same |
| Two web views in one window | Each has its own board and messages | Same |
| Clicked link | Refused; the app gets an `Open` message | Same |
| `window.open` | Refused and logged | Same |
| Message from an iframe | Ignored and logged | Same |
| `fetch` | Blocked | Blocked |
| ⌘-click | Posts the text and selector | Same |

How these were run: someone was using the Mac, so the app wasn't brought to the front. A throwaway library (not in the
repo) handed AppKit events straight to the window, told it that it was the key window, and gave it a private clipboard.
Results that hang on real focus (Tab, ⌘C, Esc) deserve a minute by hand. VoiceOver, trackpad momentum and dragging the
window edge were not tried.

## What doesn't, and what to do

1. **A popover stays open when the page is clicked.** AppKit gives the click to the web view, so Rune never sees it.
   Until Rune handles it, have the page post a message on `mousedown` and Esc, and let the app close what is open.
2. **The wheel stops at the page's end.** Swift's `PlainHTMLView` passes it on for sketches in chat. The port needs the
   same: a `WKWebView` subclass that forwards `scrollWheel:`. Needed for sketches, not for a canvas that fills its pane.
3. **A page that redraws can lose a click or a selection.** The sample rebuilds its table every second. That clears a
   selection in the table, and twice a ⌘-click on a row was not posted, probably because the row was replaced between
   press and release. The page's script is unchanged from Swift, so this is likely true there too. Not confirmed.
4. **A click in the log column didn't close the popover either**, though clicks in the toolbar, header and sidebar did.
   No web view is involved. Not looked into.

## Differences from the Swift app

- Messages from inner frames are refused, and new windows are refused by a delegate.
- The page's head is placed more strictly, so the policy always comes first.
- A clicked link is an event. The app decides whether to open it.
- A query in a picture gets an error; the Swift renderer can answer declared ones.
- `snapshot_png` passes a `Picture` (PNG, size, truncated) to a callback, where the card asked for a `Vec<u8>`.

Not ported: page zoom, and telling the page about ⌘ while it doesn't have the keyboard (`set_command_key` is there, the
app must call it from `App::on_modifiers`).

## For the canvases stage

- Host with `element_under()`. Keep `element()` for platforms where `NativeView::under_supported` is false.
- Do 1 and 2 above first.
- Run the picker in its own `WKContentWorld`. It shares the page's world today, as in Swift, so a page can post a pick
  the user never made. Treat a pick as page content until then.
- Keep a web view while its canvas is open and drop it after. Each one has its own web process.

## Draft issue for Rune (not filed)

> **A press on a hosted native view doesn't dismiss an open popover**
>
> With `El::native_view` or `El::native_view_under` hosting a `WKWebView` on macOS (rev 414027f), open a rune-kit
> `Popover` with `.close_on_escape(true)` whose content overlaps the view.
>
> 1. Click the hosted view, outside the popover.
> 2. Press Esc.
>
> Expected: the click dismisses the popover, as a click on any other element does.
> Actual: it stays open. The click goes to the hosted view and makes it first responder, so the popover's scrim never
> gets the press, and Esc then goes to the hosted view too.
>
> Occlusion is right: the popover draws over the view and gets clicks inside itself. While a dismissing overlay is open,
> could a press on a hosted view also count as an outside press? An event such as `on_native_press` on the hosting
> element would be enough for an app to do it itself.
