//! What AVFoundation says of a video file before anyone plays it: whether it can be played, its length, and a still.
//! It is asked with messages by name, so that its bindings aren't one more dependency.

use std::path::Path;
use std::ptr::null_mut;

use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, class, msg_send};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
use objc2_foundation::{NSDictionary, NSSize, NSString, NSURL};

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGImageRelease(image: *mut CGImage);
}

/// The most pixels a side of the still has.
const SIDE: f64 = 1280.0;

/// `CGImage`, which only its functions look into.
#[repr(C)]
struct CGImage {
    _own: [u8; 0],
}

// SAFETY: this is how Objective-C names a `CGImageRef`.
unsafe impl RefEncode for CGImage {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[]));
}

/// `CMTime`: `value / timescale` seconds.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Time {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

// SAFETY: the fields of `CMTime` in its order, a struct without a name of its own.
unsafe impl Encode for Time {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[
            Encoding::LongLong,
            Encoding::Int,
            Encoding::UInt,
            Encoding::LongLong,
        ],
    );
}

// SAFETY: a pointer to the struct above.
unsafe impl RefEncode for Time {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

impl Time {
    const VALID: u32 = 1;
    /// Set in a time that is infinite or isn't known.
    const NO_NUMBER: u32 = 4 | 8 | 16;
    const SCALE: i32 = 600;

    fn at(seconds: f64) -> Self {
        #[expect(clippy::cast_possible_truncation, reason = "a second at most")]
        let value = (seconds * f64::from(Self::SCALE)) as i64;
        Self {
            value,
            timescale: Self::SCALE,
            flags: Self::VALID,
            epoch: 0,
        }
    }

    fn seconds(self) -> Option<f64> {
        let is_number = self.flags & (Self::VALID | Self::NO_NUMBER) == Self::VALID;
        #[expect(clippy::cast_precision_loss, reason = "a video's length")]
        let seconds = self.value as f64 / f64::from(self.timescale);
        (is_number && seconds.is_finite() && seconds > 0.0).then_some(seconds)
    }
}

pub struct Video {
    pub seconds: Option<f64>,
    /// A picture from near the start, the way up it is shown, as a PNG file.
    pub still: Option<Vec<u8>>,
}

/// Reads the file. `None` when this Mac can't play it. Blocks.
pub fn read(path: &Path) -> Option<Video> {
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        let options: Option<&NSDictionary> = None;
        // SAFETY: the class method takes a URL and a dictionary that may be nil, and returns an asset. Without options
        // an asset from a file doesn't follow references to the web.
        let asset: Retained<AnyObject> =
            unsafe { msg_send![class!(AVURLAsset), URLAssetWithURL: &*url, options: options] };
        // SAFETY: a property that is a `BOOL`. An asset may be asked on any thread, and waits until it knows.
        let is_playable: bool = unsafe { msg_send![&*asset, isPlayable] };
        if !is_playable {
            return None;
        }
        // SAFETY: a property that is a `CMTime`, which `Time` is laid out as.
        let length: Time = unsafe { msg_send![&*asset, duration] };
        let seconds = length.seconds();
        Some(Video {
            seconds,
            still: still(&asset, seconds.unwrap_or_default()),
        })
    })
}

fn still(asset: &AnyObject, length: f64) -> Option<Vec<u8>> {
    // SAFETY: the class method takes an asset and returns a generator.
    let generator: Retained<AnyObject> =
        unsafe { msg_send![class!(AVAssetImageGenerator), assetImageGeneratorWithAsset: asset] };
    // SAFETY: a property that is a `BOOL`.
    let () = unsafe { msg_send![&*generator, setAppliesPreferredTrackTransform: true] };
    // SAFETY: a property that is a `CGSize`, which `NSSize` is.
    let () = unsafe { msg_send![&*generator, setMaximumSize: NSSize::new(SIDE, SIDE)] };
    // A little way in: the very first frame of an edited video is often black.
    [(length / 4.0).min(1.0), 0.0]
        .into_iter()
        .find_map(|at| picture(&generator, Time::at(at)))
}

fn picture(generator: &AnyObject, at: Time) -> Option<Vec<u8>> {
    let (actual, error) = (null_mut::<Time>(), null_mut::<*mut AnyObject>());
    // SAFETY: both pointers may be null when the caller doesn't ask. The image is null or the caller's to release.
    let image: *mut CGImage =
        unsafe { msg_send![generator, copyCGImageAtTime: at, actualTime: actual, error: error] };
    if image.is_null() {
        return None;
    }
    // SAFETY: `image` is a live `CGImage`, which the new object keeps for itself.
    let drawn: Retained<NSBitmapImageRep> =
        unsafe { msg_send![NSBitmapImageRep::alloc(), initWithCGImage: image] };
    // SAFETY: it was copied for this function, which doesn't use it any more.
    unsafe { CGImageRelease(image) };
    let properties = NSDictionary::new();
    // SAFETY: a PNG needs no properties, so none is of a wrong type.
    let png = unsafe {
        drawn.representationUsingType_properties(NSBitmapImageFileType::PNG, &properties)
    };
    png.map(|data| data.to_vec())
}
