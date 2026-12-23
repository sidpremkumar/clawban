//! The Core Animation layers.
//!
//! One of the four modules where `unsafe` is allowed; every block needs a `// SAFETY:` comment. Nothing here hands out a
//! pointer or a Core Animation type.
#![allow(unsafe_code)]

use std::f64::consts::TAU;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSView;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath, CGPath};
use objc2_foundation::{NSArray, NSNumber, NSString};
use objc2_quartz_core::{
    CABasicAnimation, CAFrameRateRange, CAGradientLayer, CAKeyframeAnimation, CALayer,
    CAMediaTiming, CAMediaTimingFunction, CAPropertyAnimation, CAShapeLayer, kCAFillRuleEvenOdd,
    kCAGradientLayerConic, kCALineCapRound, kCALineJoinRound,
};
use rune::color::srgb_encode;
use rune::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rune::{Color, NativeView};

use super::Loop;
use crate::board::claw;
use crate::effects::{ARC, BEAT, CALM, COMET, LAP, PULSE, RING, TURN, comet};
use crate::theme::ThemeColor;

/// A display's most pixels a point. One with fewer shows the layer scaled down.
const PIXELS: f64 = 2.0;
const ROTATION: &str = "transform.rotation.z";

/// Puts the layer of `what` in `slot`, this big. Does nothing off the main thread, where a slot has no view.
pub(super) fn fill(slot: &NativeView, what: Loop, [width, height]: [f32; 2]) {
    let (Some(_main), Ok(handle)) = (MainThreadMarker::new(), slot.window_handle()) else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // SAFETY: an AppKit handle holds a valid NSView, which `slot` keeps alive for the length of this borrow, on the main
    // thread.
    let view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let Some(parent) = view.layer() else { return };
    let room = f64::from(what.room());
    let size = [width, height].map(|side| f64::from(side) - 2.0 * room);
    let place = rect([room, room], size);
    // Layers and not views: a slot with a view in it is a stop for the Tab key.
    let add = |layer: &CALayer| {
        layer.setFrame(place);
        parent.addSublayer(layer);
    };
    match what {
        Loop::Arc { ink, line, .. } => add(&arc(ink, size[0], f64::from(line))),
        Loop::Comet { ink, radius } => add(&light(ink, size, f64::from(radius))),
        Loop::Ring { ink, .. } => add(&ring(ink, size[0])),
        Loop::Claw { ink, .. } => {
            for side in claw::SIDES {
                parent.addSublayer(&arm(ink, size[0], side));
            }
        }
    }
}

fn rect([x, y]: [f64; 2], [width, height]: [f64; 2]) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(width, height))
}

/// Rune's colours are linear, Core Animation's aren't.
fn ink(color: Color) -> CFRetained<CGColor> {
    let [r, g, b] = [color.r, color.g, color.b].map(|part| f64::from(srgb_encode(part)));
    CGColor::new_srgb(r, g, b, f64::from(color.a))
}

/// A line this thick along `path`, with round ends.
fn stroke(path: &CGPath, color: Color, line: f64) -> Retained<CAShapeLayer> {
    let layer = CAShapeLayer::new();
    layer.setContentsScale(PIXELS);
    layer.setPath(Some(path));
    layer.setFillColor(None);
    layer.setStrokeColor(Some(&ink(color)));
    layer.setLineWidth(line);
    // SAFETY: constants of the framework, there for as long as the process.
    unsafe {
        layer.setLineCap(kCALineCapRound);
        layer.setLineJoin(kCALineJoinRound);
    }
    layer
}

/// Runs `animation` without an end, a round in `seconds`. Every one starts at the same moment, long past, so one that
/// takes another's place goes on where that was.
fn run(layer: &CALayer, animation: &CAPropertyAnimation, name: &NSString, seconds: f64) {
    animation.setBeginTime(1.0);
    animation.setDuration(seconds);
    animation.setRepeatCount(f32::INFINITY);
    animation.setRemovedOnCompletion(false);
    animation.setPreferredFrameRateRange(CAFrameRateRange::new(CALM, CALM, CALM));
    layer.addAnimation_forKey(animation, Some(name));
}

/// Animates `property` from one number to another, slowing down as `eased` says.
fn between(
    layer: &CALayer,
    property: &str,
    [from, to]: [f64; 2],
    seconds: f64,
    eased: Option<[f32; 4]>,
) {
    let property = NSString::from_str(property);
    let animation = CABasicAnimation::animationWithKeyPath(Some(&property));
    let [from, to] = [from, to].map(NSNumber::new_f64);
    // SAFETY: only properties that are numbers are animated here.
    unsafe {
        animation.setFromValue(Some(AsRef::<AnyObject>::as_ref(&*from)));
        animation.setToValue(Some(AsRef::<AnyObject>::as_ref(&*to)));
    }
    animation.setTimingFunction(eased.map(curve).as_deref());
    run(layer, &animation, &property, seconds);
}

fn curve([x1, y1, x2, y2]: [f32; 4]) -> Retained<CAMediaTimingFunction> {
    CAMediaTimingFunction::functionWithControlPoints(x1, y1, x2, y2)
}

/// Turns the layer about its middle.
fn turn(layer: &CALayer, seconds: f64) {
    between(layer, ROTATION, [0.0, TAU], seconds, None);
}

fn arc(color: Color, size: f64, line: f64) -> Retained<CALayer> {
    let path = CGMutablePath::new();
    let [from, to] = ARC.map(|turn| f64::from(turn) * TAU);
    let middle = size / 2.0;
    // SAFETY: a live path, and no transform.
    unsafe {
        CGMutablePath::add_arc(
            Some(&path),
            std::ptr::null(),
            middle,
            middle,
            middle,
            from,
            to,
            false,
        );
    }
    let layer = stroke(&path, color, line);
    layer.setBounds(rect([0.0, 0.0], [size, size]));
    turn(&layer, TURN);
    Retained::into_super(layer)
}

/// The comet: a gradient round the middle that turns behind a mask with the shape of the card's edge.
fn light(color: ThemeColor, [width, height]: [f64; 2], radius: f64) -> Retained<CALayer> {
    let line = f64::from(COMET);
    let edge = CGMutablePath::new();
    for inset in [0.0, line] {
        let inside = [width, height].map(|side| (side - 2.0 * inset).max(0.0));
        let round = (radius - inset).clamp(0.0, inside[0].min(inside[1]) / 2.0);
        let inside = rect([inset, inset], inside);
        // SAFETY: a live path, no transform, and corners no larger than half of the rectangle.
        unsafe {
            CGMutablePath::add_rounded_rect(Some(&edge), std::ptr::null(), inside, round, round);
        }
    }
    let mask = CAShapeLayer::new();
    mask.setContentsScale(PIXELS);
    mask.setPath(Some(&edge));
    // SAFETY: a constant of the framework, there for as long as the process.
    mask.setFillRule(unsafe { kCAFillRuleEvenOdd });

    // Wide enough to cover the card however it is turned.
    let side = width.hypot(height).ceil();
    let gradient = CAGradientLayer::new();
    // SAFETY: as above.
    gradient.setType(unsafe { kCAGradientLayerConic });
    gradient.setStartPoint(CGPoint::new(0.5, 0.5));
    // It starts at twelve o'clock.
    gradient.setEndPoint(CGPoint::new(0.5, 0.0));
    let stops = comet(color);
    let places: Vec<_> = stops.iter().map(|(at, _)| NSNumber::new_f32(*at)).collect();
    gradient.setLocations(Some(&NSArray::from_retained_slice(&places)));
    let inks: Vec<_> = stops.iter().map(|(_, color)| ink(*color)).collect();
    let inks: Vec<&AnyObject> = inks.iter().map(|ink| (**ink).as_ref()).collect();
    // SAFETY: an array of CGColors, which is what the layer takes.
    unsafe { gradient.setColors(Some(&NSArray::from_slice(&inks))) };
    gradient.setFrame(rect(
        [(width - side) / 2.0, (height - side) / 2.0],
        [side, side],
    ));
    turn(&gradient, LAP);

    let layer = CALayer::new();
    layer.addSublayer(&gradient);
    // SAFETY: a new layer that is in no other tree.
    unsafe { layer.setMask(Some(&mask)) };
    layer
}

/// What grows out of a dot. It is as large as the dot at first, and covers it with the dot's own colour.
fn ring(color: ThemeColor, size: f64) -> Retained<CALayer> {
    let layer = CALayer::new();
    layer.setContentsScale(PIXELS);
    layer.setCornerRadius(size / 2.0);
    layer.setBackgroundColor(Some(&ink(color.color())));
    layer.setOpacity(0.0);
    let grown = 1.0 + 2.0 * f64::from(PULSE) / size;
    let slowing = Some([0.0, 0.0, 0.58, 1.0]);
    between(&layer, "transform.scale", [1.0, grown], BEAT, slowing);
    between(&layer, "opacity", [RING, 0.0], BEAT, slowing);
    layer
}

/// One arm of the claw, opening and closing about its shoulder.
fn arm(color: Color, size: f64, side: f32) -> Retained<CALayer> {
    let unit = size / f64::from(claw::BOX);
    let ([first, rest @ ..], shoulder) = claw::closed_arm(side);
    let at = |[x, y]: [f32; 2]| [f64::from(x) * unit, f64::from(y) * unit];
    let path = CGMutablePath::new();
    // SAFETY: a live path, and no transform.
    unsafe {
        let [x, y] = at(first);
        CGMutablePath::move_to_point(Some(&path), std::ptr::null(), x, y);
        for [x, y] in rest.map(at) {
            CGMutablePath::add_line_to_point(Some(&path), std::ptr::null(), x, y);
        }
    }
    let layer = stroke(&path, color, f64::from(claw::LINE) * unit);
    layer.setAnchorPoint({
        let [x, y] = shoulder.map(|part| f64::from(part / claw::BOX));
        CGPoint::new(x, y)
    });
    layer.setFrame(rect([0.0, 0.0], [size, size]));

    let property = NSString::from_str(ROTATION);
    let animation = CAKeyframeAnimation::animationWithKeyPath(Some(&property));
    let angles = [0.0, claw::angle(side, 1.0), 0.0].map(NSNumber::new_f32);
    let angles = angles
        .each_ref()
        .map(|angle| AsRef::<AnyObject>::as_ref(&**angle));
    // SAFETY: a rotation goes through numbers.
    unsafe { animation.setValues(Some(&NSArray::from_slice(&angles))) };
    let eased = [(); 2].map(|()| curve([0.42, 0.0, 0.58, 1.0]));
    animation.setTimingFunctions(Some(&NSArray::from_retained_slice(&eased)));
    run(&layer, &animation, &property, claw::GRAB_SECONDS);
    Retained::into_super(layer)
}
