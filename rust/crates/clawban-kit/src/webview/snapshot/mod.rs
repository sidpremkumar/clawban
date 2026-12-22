//! Draws a page to a PNG: loaded in a web view of its own, in a window off every screen, and drawn whole or in part.

mod apart;
mod step;

use std::cell::{Cell, RefCell};
use std::ptr;
use std::rc::{Rc, Weak};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSBitmapImageFileType, NSBitmapImageRep, NSColor, NSColorSpace,
    NSDeviceRGBColorSpace, NSGraphicsContext, NSImage, NSImageInterpolation, NSRectFill, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{NSDictionary, NSError, NSNumber, NSPoint, NSRect, NSSize, NSTimer};
use objc2_web_kit::WKSnapshotConfiguration;

use self::step::{Drawn, Effect, Event, Measured, Rect, State};
use super::message::{PageEvent, PageMessage};
use super::page::{Backdrop, Page};
use super::{ThemeColor, WebViewError, answer_script, board_script};

pub use self::apart::{Answers, Asked, Drawing, draw};

/// What to draw. Sizes are CSS pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct SnapshotSize {
    /// The page is laid out this wide.
    pub width: u32,
    /// `None` for as tall as the page is.
    pub height: Option<u32>,
    /// PNG pixels for each CSS pixel.
    pub scale: u32,
    /// Draw only the first element that matches this CSS selector.
    pub selector: Option<String>,
    /// The picture ends at this distance from the top of the page.
    pub max_height: u32,
}

impl SnapshotSize {
    /// The whole page at this width, two pixels to one so text is sharp.
    pub fn width(width: u32) -> Self {
        Self {
            width,
            height: None,
            scale: 2,
            selector: None,
            max_height: 10_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub png: Vec<u8>,
    /// Size in CSS pixels. The PNG's is this times the scale.
    pub width: u32,
    pub height: u32,
    /// The page went on below `max_height`.
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum SnapshotError {
    #[error("The canvas didn't load: {0}")]
    LoadFailed(String),
    #[error("Nothing on the canvas matches the selector \"{0}\".")]
    NoMatch(String),
    #[error("The canvas is empty, so there is nothing to draw.")]
    Empty,
    #[error("The canvas took too long to draw.")]
    TimedOut,
    #[error("Couldn't take the picture: {0}")]
    DrawFailed(String),
}

pub(super) struct Request {
    /// The whole document, wrapper included.
    pub document: String,
    pub board: Option<String>,
    pub background: ThemeColor,
    pub size: SnapshotSize,
}

/// Hears what a page asks by name, over which time, and answers with [`Job::answer`], at once or later.
type OnQuery = Box<dyn Fn(&Rc<Job>, u32, String, String)>;

/// What a page is told that no data source stands behind.
pub(super) fn refuse(job: &Rc<Job>, id: u32, _: String, _: String) {
    let why = "Queries are not available in pictures yet.";
    job.answer(id, &Err(why.to_owned()));
}

type Done = Box<dyn FnOnce(Result<Picture, SnapshotError>)>;

pub(super) struct Job {
    request: Request,
    state: Cell<State>,
    /// Closed as soon as the job is done; timers may hold the job itself a little longer.
    stage: RefCell<Option<Stage>>,
    done: Cell<Option<Done>>,
}

struct Stage {
    page: Page,
    window: Retained<NSWindow>,
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.window.orderOut(None);
        self.window.setContentView(None);
    }
}

pub(super) fn take(
    main: MainThreadMarker,
    mut request: Request,
    on_query: OnQuery,
    done: impl FnOnce(Result<Picture, SnapshotError>) + 'static,
) -> Weak<Job> {
    let size = &mut request.size;
    (size.width, size.scale) = (size.width.clamp(1, 10_000), size.scale.clamp(1, 3));
    let job = Rc::new(Job {
        stage: RefCell::new(Some(Stage::new(main, f64::from(size.width)))),
        request,
        state: Cell::new(State::Loading),
        done: Cell::new(Some(Box::new(done))),
    });
    // The timers keep the job alive; the page only knows it weakly.
    job.after(step::LOAD_DEADLINE, |job| job.on(Event::LoadTimedOut));
    job.after(step::DEADLINE, |job| job.on(Event::TimedOut));
    let weak = Rc::downgrade(&job);
    job.with_page(|page| {
        page.on_event(move |event| {
            let Some(job) = weak.upgrade() else { return };
            match event {
                PageEvent::Loaded => job.on(Event::Loaded),
                PageEvent::LoadFailed(reason) => job.on(Event::LoadFailed(reason)),
                // One that waits for an answer never settles, so each gets one.
                PageEvent::Message(PageMessage::Query { id, name, range }) => {
                    on_query(&job, id, name, range);
                }
                _ => {}
            }
        });
        page.load(&job.request.document, None);
    });
    Rc::downgrade(&job)
}

impl Stage {
    fn new(main: MainThreadMarker, width: f64) -> Self {
        const HEIGHT: f64 = 800.0;
        let page = Page::new(main, width, HEIGHT, Backdrop::Opaque);
        // Off every screen, but a real window: a web view that isn't in one doesn't paint.
        let frame = NSRect::new(
            NSPoint::new(-40_000.0, -40_000.0),
            NSSize::new(width, HEIGHT),
        );
        // SAFETY: made on the main thread. AppKit must not release it on close, since `Retained` does.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(main),
                frame,
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setContentView(Some(page.view()));
        window.orderBack(None);
        Self { page, window }
    }
}

impl Job {
    pub(super) fn answer(&self, id: u32, answer: &Asked) {
        self.with_page(|page| page.evaluate(&answer_script(id, answer), |_| {}));
    }

    fn with_page(&self, act: impl FnOnce(&Page)) {
        if let Some(stage) = &*self.stage.borrow() {
            act(&stage.page);
        }
    }

    fn after(self: &Rc<Self>, seconds: f64, act: impl Fn(&Rc<Self>) + 'static) {
        let job = Rc::clone(self);
        let block = RcBlock::new(move |_: ptr::NonNull<NSTimer>| act(&job));
        // SAFETY: a job lives on the main thread, whose run loop the timer is added to, so the block never leaves it.
        unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block) };
    }

    fn on(self: &Rc<Self>, event: Event) {
        let (state, effects) = step::step(self.state.get(), event, &self.request.size);
        self.state.set(state);
        for effect in effects {
            self.run(effect);
        }
    }

    fn run(self: &Rc<Self>, effect: Effect) {
        match effect {
            Effect::HandOverBoard => self.with_page(|page| {
                if let Some(board) = &self.request.board {
                    page.evaluate(&board_script(board), |_| {});
                }
            }),
            Effect::MeasureIn(seconds) => self.after(seconds, Self::measure),
            Effect::Resize(height) => {
                if let Some(stage) = &*self.stage.borrow() {
                    let size = NSSize::new(f64::from(self.request.size.width), height);
                    stage.window.setContentSize(size);
                    stage.page.view().setFrameSize(size);
                }
            }
            Effect::Draw(rect) => self.draw(rect),
            Effect::Finish(result) => {
                // Out of WebKit's callback first: this closes the web view the callback is for.
                let result = Cell::new(Some(result));
                self.after(0.0, move |job| {
                    if let Some(result) = result.take() {
                        job.finish(result);
                    }
                });
            }
        }
    }

    fn finish(&self, result: Result<Drawn, SnapshotError>) {
        self.stage.take();
        if let Some(done) = self.done.take() {
            done(result.map(|drawn| Picture {
                png: drawn.png,
                width: drawn.rect.width as u32,
                height: drawn.rect.height as u32,
                truncated: drawn.truncated,
            }));
        }
    }

    fn measure(self: &Rc<Self>) {
        // `scrollHeight` is never less than the view's own height, so for a page that doesn't overflow the bottom of
        // the body is its height.
        const MEASURE: &str = include_str!("measure.js");
        let selector = serde_json::Value::from(self.request.size.selector.clone());
        let job = Rc::clone(self);
        self.with_page(|page| {
            page.evaluate(
                &format!("({})({selector})", MEASURE.trim_end()),
                move |value| {
                    let measured = value.and_then(|value| {
                        serde_json::from_value::<Measured>(value)
                            .map_err(|error| WebViewError::Json(error.to_string()))
                    });
                    job.on(Event::Measured(measured.ok()));
                },
            );
        });
    }

    fn draw(self: &Rc<Self>, rect: Rect) {
        let Some(stage) = &*self.stage.borrow() else {
            return;
        };
        let scale = f64::from(self.request.size.scale);
        let pixels = (rect.width * scale, rect.height * scale);
        let background = self.request.background;
        let job = Rc::clone(self);
        let block = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
            // SAFETY: WebKit passes each as nil or a live object, valid until the block returns.
            let (image, error) = unsafe { (image.as_ref(), error.as_ref()) };
            let png = match (image, error) {
                (Some(image), _) => encode(image, pixels, background),
                (None, Some(error)) => Err(error.localizedDescription().to_string()),
                (None, None) => Err("no image came back".to_owned()),
            };
            job.on(Event::Drawn(png));
        });
        // SAFETY: live objects, on the main thread; WebKit copies the block and calls it there.
        unsafe {
            let configuration = WKSnapshotConfiguration::new(stage.page.main());
            configuration.setRect(NSRect::new(
                NSPoint::new(rect.x, rect.y),
                NSSize::new(rect.width, rect.height),
            ));
            // Drawn at the picture's own width, so text is sharp instead of scaled up afterwards.
            let width = pixels.0 / stage.window.backingScaleFactor().max(1.0);
            configuration.setSnapshotWidth(Some(&NSNumber::new_f64(width)));
            configuration.setAfterScreenUpdates(true);
            stage
                .page
                .view()
                .takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &block);
        }
    }
}

/// The picture as a PNG of exactly this many pixels, on the page's background: a PNG for GitHub shouldn't be see-through.
fn encode(
    image: &NSImage,
    (width, height): (f64, f64),
    background: ThemeColor,
) -> Result<Vec<u8>, String> {
    let failed = || format!("couldn't make a picture of {width}×{height} pixels");
    // SAFETY: null planes make AppKit allocate the pixels itself, for the layout described here.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            ptr::null_mut(),
            width as isize,
            height as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }
    .and_then(|bitmap| bitmap.bitmapImageRepByRetaggingWithColorSpace(&NSColorSpace::sRGBColorSpace()))
    .ok_or_else(failed)?;
    let context =
        NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap).ok_or_else(failed)?;
    let all = NSRect::new(NSPoint::ZERO, NSSize::new(width, height));
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    context.setImageInterpolation(NSImageInterpolation::High);
    let ThemeColor { r, g, b, .. } = background;
    NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0).setFill();
    NSRectFill(all);
    image.drawInRect(all);
    NSGraphicsContext::restoreGraphicsState_class();
    // SAFETY: no properties are passed, so none can have the wrong type.
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    };
    png.map(|data| data.to_vec()).ok_or_else(failed)
}
