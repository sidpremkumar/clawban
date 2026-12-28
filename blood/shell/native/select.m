// Scene-wide text selection: CoreText hit-testing and band rects for Blood's Kind.Text nodes, plus a non-blocking
// Core Animation highlight overlay so any text in the app can be highlighted and copied without touching Blood's renderer.
#import "shell.h"
#import <CoreText/CoreText.h>

// Maps Blood's ui.FACE_* slots (and Clawban's registered user faces in kit/text/lay.blood and kit/theme/traits.blood)
// to the same NSFont/CTFont CoreText shapes on macOS.
static CTFontRef select_font(float size_pt, uint32_t face) {
    CGFloat pt = size_pt > 0.0f ? (CGFloat)size_pt : 13.0;
    NSFont *font = nil;
    switch (face) {
        case 1: font = [NSFont systemFontOfSize:pt weight:NSFontWeightMedium]; break;
        case 2: font = [NSFont systemFontOfSize:pt weight:NSFontWeightSemibold]; break;
        case 3: font = [NSFont systemFontOfSize:pt weight:NSFontWeightBold]; break;
        case 4: font = [NSFont monospacedSystemFontOfSize:pt weight:NSFontWeightRegular]; break;
        case 5: font = [NSFont systemFontOfSize:pt weight:NSFontWeightLight]; break;
        case 6: font = [NSFont monospacedSystemFontOfSize:pt weight:NSFontWeightRegular]; break;
        case 16: font = [NSFont fontWithName:@"HelveticaNeue-Italic" size:pt]; break;
        case 17: font = [NSFont fontWithName:@"HelveticaNeue-MediumItalic" size:pt]; break;
        case 18: font = [NSFont fontWithName:@"Didot-Bold" size:pt]; break;
        case 19: font = [NSFont fontWithName:@"ArialRoundedMTBold" size:pt]; break;
        default: break;
    }
    if (!font) font = [NSFont systemFontOfSize:pt weight:NSFontWeightRegular];
    return (__bridge_retained CTFontRef)font;
}

// Builds a UTF-16 code-unit index -> UTF-8 byte offset table of length `u16_len + 1`.
// Guarantees every returned byte index lies on a valid UTF-8 scalar boundary.
static void build_utf_maps(const uint8_t *utf8, size_t len, size_t **out_u16_to_u8, size_t *out_u16_len) {
    // At most `len` UTF-16 code units for `len` UTF-8 bytes (1-byte ASCII -> 1, 2-byte -> 1, 3-byte -> 1, 4-byte -> 2).
    size_t *map = calloc(len + 1, sizeof(size_t));
    size_t u16 = 0, i = 0;
    while (i < len) {
        uint8_t b = utf8[i];
        size_t step = 1, units = 1;
        if ((b & 0x80u) == 0) {
            step = 1, units = 1;
        } else if ((b & 0xE0u) == 0xC0u && i + 1 < len) {
            step = 2, units = 1;
        } else if ((b & 0xF0u) == 0xE0u && i + 2 < len) {
            step = 3, units = 1;
        } else if ((b & 0xF8u) == 0xF0u && i + 3 < len) {
            step = 4, units = 2;
        }
        map[u16] = i;
        if (units == 2 && u16 + 1 <= len) map[u16 + 1] = i;
        u16 += units;
        i += step;
    }
    map[u16] = len;
    *out_u16_to_u8 = map;
    *out_u16_len = u16;
}

static size_t u8_to_u16(const size_t *u16_to_u8, size_t u16_len, size_t u8_off) {
    size_t lo = 0, hi = u16_len;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        if (u16_to_u8[mid] < u8_off) lo = mid + 1;
        else hi = mid;
    }
    return lo;
}

static const CGFloat FRAME_H = 100000.0;

static CTFrameRef make_frame(NSString *str, float size_pt, uint32_t face, uint32_t align, float width) {
    CTFontRef font = select_font(size_pt, face);
    CTTextAlignment ct_align = align == 1 ? kCTTextAlignmentCenter : align == 2 ? kCTTextAlignmentRight : kCTTextAlignmentLeft;
    CTLineBreakMode wrap = kCTLineBreakByWordWrapping;
    CTParagraphStyleSetting settings[2] = {
        { kCTParagraphStyleSpecifierAlignment, sizeof(ct_align), &ct_align },
        { kCTParagraphStyleSpecifierLineBreakMode, sizeof(wrap), &wrap },
    };
    CTParagraphStyleRef para = CTParagraphStyleCreate(settings, 2);
    NSDictionary *attrs = @{
        (__bridge id)kCTFontAttributeName: (__bridge id)font,
        (__bridge id)kCTParagraphStyleAttributeName: (__bridge id)para,
    };
    NSAttributedString *attr = [[NSAttributedString alloc] initWithString:str attributes:attrs];
    CTFramesetterRef setter = CTFramesetterCreateWithAttributedString((__bridge CFAttributedStringRef)attr);
    // Add 1pt slack so rounding differences never force an extra wrap compared to Blood's Metal text box.
    CGPathRef path = CGPathCreateWithRect(CGRectMake(0, 0, fmax(1.0, (double)width + 1.0), FRAME_H), NULL);
    CTFrameRef frame = CTFramesetterCreateFrame(setter, CFRangeMake(0, 0), path, NULL);
    CGPathRelease(path);
    CFRelease(setter);
    CFRelease(para);
    CFRelease(font);
    return frame;
}

// Returns the nearest UTF-8 byte boundary (`near`) for point `(x, y)` relative to the text box's top-left,
// and writes the character-at-point UTF-8 byte offset (`on`) into `*out_on`.
uint64_t shell_text_hit(const uint8_t *text, size_t len, float size_pt, uint32_t face, uint32_t align,
    float width, float height, float x, float y, uint64_t *out_on, size_t out_on_cap) {
    if (out_on && out_on_cap > 0) out_on[0] = 0;
    if (!text || len == 0) return 0;
    @autoreleasepool {
        NSString *str = [[NSString alloc] initWithBytes:text length:len encoding:NSUTF8StringEncoding];
        if (!str || str.length == 0) return 0;
        size_t *u16_to_u8 = NULL;
        size_t u16_len = 0;
        build_utf_maps(text, len, &u16_to_u8, &u16_len);
        if (u16_len != str.length) {
            free(u16_to_u8);
            return 0;
        }
        CTFrameRef frame = make_frame(str, size_pt, face, align, width);
        CFArrayRef lines = CTFrameGetLines(frame);
        CFIndex count = CFArrayGetCount(lines);
        uint64_t near_u8 = 0, on_u8 = 0;
        if (count > 0) {
            CGPoint *origins = calloc((size_t)count, sizeof(CGPoint));
            CTFrameGetLineOrigins(frame, CFRangeMake(0, 0), origins);
            if (y < -2.0f) {
                near_u8 = 0, on_u8 = 0;
            } else {
                CFIndex chosen = count - 1;
                for (CFIndex i = 0; i < count; i++) {
                    CTLineRef line = (CTLineRef)CFArrayGetValueAtIndex(lines, i);
                    CGFloat asc = 0, desc = 0, lead = 0;
                    CTLineGetTypographicBounds(line, &asc, &desc, &lead);
                    CGFloat base_y = FRAME_H - origins[i].y;
                    CGFloat top_y = fmax(0.0, base_y - asc);
                    CGFloat bot_y = base_y + desc + lead;
                    if (i == 0 && count == 1 && height > 0.0f) top_y = 0.0, bot_y = height;
                    if (y < bot_y || i + 1 == count) {
                        chosen = i;
                        if (i > 0 && y < top_y) {
                            // Pick whichever of the previous or current line is closer vertically.
                            CTLineRef prev = (CTLineRef)CFArrayGetValueAtIndex(lines, i - 1);
                            CGFloat pa = 0, pd = 0, pl = 0;
                            CTLineGetTypographicBounds(prev, &pa, &pd, &pl);
                            CGFloat prev_bot = (FRAME_H - origins[i - 1].y) + pd;
                            if (fabs((double)y - prev_bot) < fabs((double)y - top_y)) chosen = i - 1;
                        }
                        break;
                    }
                }
                CTLineRef line = (CTLineRef)CFArrayGetValueAtIndex(lines, chosen);
                CFRange range = CTLineGetStringRange(line);
                CGFloat lx = (CGFloat)x - origins[chosen].x;
                CFIndex idx = CTLineGetStringIndexForPosition(line, CGPointMake(lx, 0));
                if (idx == kCFNotFound) idx = lx <= 0 ? range.location : range.location + range.length;
                if (idx < range.location) idx = range.location;
                if (idx > range.location + range.length) idx = range.location + range.length;
                // Don't land past a trailing newline on non-last lines.
                if (idx > range.location && idx == range.location + range.length && (size_t)idx > 0
                    && u16_to_u8[idx - 1] < len && text[u16_to_u8[idx - 1]] == '\n') {
                    idx -= 1;
                }
                near_u8 = u16_to_u8[idx];
                // For `on` (character under pointer for double-click word selection), walk glyphs on this line.
                CFIndex on_idx = idx;
                if (range.length > 0 && idx >= range.location + range.length) on_idx = range.location + range.length - 1;
                if (range.length > 0 && idx > range.location) {
                    CGFloat right_x = CTLineGetOffsetForStringIndex(line, idx, NULL);
                    CGFloat prev_x = CTLineGetOffsetForStringIndex(line, idx - 1, NULL);
                    if (lx < right_x && lx >= prev_x) on_idx = idx - 1;
                }
                if (on_idx < 0) on_idx = 0;
                if ((size_t)on_idx > u16_len) on_idx = (CFIndex)u16_len;
                on_u8 = u16_to_u8[on_idx];
            }
            free(origins);
        }
        CFRelease(frame);
        free(u16_to_u8);
        if (out_on && out_on_cap > 0) out_on[0] = on_u8;
        return near_u8;
    }
}

// Writes per-line highlight band rects (in text-box-local coordinates; clip fields zeroed for caller to fill)
// for UTF-8 byte range `[from, to)` into `out[0..cap]`. Returns number of bands written.
uint64_t shell_text_bands(const uint8_t *text, size_t len, float size_pt, uint32_t face, uint32_t align,
    float width, float height, uint64_t from, uint64_t to, SelectBand *out, size_t cap) {
    if (!text || len == 0 || !out || cap == 0 || from >= to) return 0;
    if (to > len) to = len;
    @autoreleasepool {
        NSString *str = [[NSString alloc] initWithBytes:text length:len encoding:NSUTF8StringEncoding];
        if (!str || str.length == 0) return 0;
        size_t *u16_to_u8 = NULL;
        size_t u16_len = 0;
        build_utf_maps(text, len, &u16_to_u8, &u16_len);
        if (u16_len != str.length) {
            free(u16_to_u8);
            return 0;
        }
        size_t u16_from = u8_to_u16(u16_to_u8, u16_len, (size_t)from);
        size_t u16_to = u8_to_u16(u16_to_u8, u16_len, (size_t)to);
        CTFrameRef frame = make_frame(str, size_pt, face, align, width);
        CFArrayRef lines = CTFrameGetLines(frame);
        CFIndex count = CFArrayGetCount(lines);
        uint64_t written = 0;
        if (count > 0) {
            CGPoint *origins = calloc((size_t)count, sizeof(CGPoint));
            CTFrameGetLineOrigins(frame, CFRangeMake(0, 0), origins);
            for (CFIndex i = 0; i < count && written < cap; i++) {
                CTLineRef line = (CTLineRef)CFArrayGetValueAtIndex(lines, i);
                CFRange range = CTLineGetStringRange(line);
                size_t l_start = (size_t)range.location;
                size_t l_end = l_start + (size_t)range.length;
                if (l_end <= u16_from || l_start >= u16_to) continue;
                size_t s = l_start > u16_from ? l_start : u16_from;
                size_t e = l_end < u16_to ? l_end : u16_to;
                // Exclude trailing newline from line width calculation, but give empty selected lines a narrow sliver.
                size_t draw_e = e;
                bool ends_nl = draw_e > s && draw_e == l_end && u16_to_u8[draw_e - 1] < len && text[u16_to_u8[draw_e - 1]] == '\n';
                if (ends_nl) draw_e -= 1;
                CGFloat x0 = origins[i].x + CTLineGetOffsetForStringIndex(line, (CFIndex)s, NULL);
                CGFloat x1 = origins[i].x + CTLineGetOffsetForStringIndex(line, (CFIndex)draw_e, NULL);
                CGFloat bx = fmin(x0, x1);
                CGFloat bw = fabs(x1 - x0);
                if (bw < 0.5 && ends_nl) bw = 4.0;
                if (bw < 0.5) continue;
                CGFloat asc = 0, desc = 0, lead = 0;
                CTLineGetTypographicBounds(line, &asc, &desc, &lead);
                CGFloat base_y = FRAME_H - origins[i].y;
                CGFloat by = fmax(0.0, base_y - asc);
                CGFloat bh = fmax(asc + desc, 1.0);
                if (count == 1 && height > 0.0f) {
                    // Center vertically within single-line text boxes (e.g. slight padding/leading difference).
                    if (bh > height) bh = height;
                    by = fmax(0.0, (height - bh) * 0.5);
                }
                out[written++] = (SelectBand){
                    .x = (float)bx, .y = (float)by, .w = (float)bw, .h = (float)bh,
                    .clip_x = 0, .clip_y = 0, .clip_w = 0, .clip_h = 0,
                };
            }
            free(origins);
        }
        CFRelease(frame);
        free(u16_to_u8);
        return written;
    }
}

// MARK: Non-blocking highlight overlay

@interface ShellSelectOverlay : NSView
@property NSMutableArray<CALayer *> *bands;
@end
@implementation ShellSelectOverlay
- (BOOL)isFlipped { return YES; }
- (NSView *)hitTest:(NSPoint)point { (void)point; return nil; }
@end

static ShellSelectOverlay *find_overlay(NSView *content) {
    for (NSView *v in content.subviews) if ([v isKindOfClass:ShellSelectOverlay.class]) return (ShellSelectOverlay *)v;
    return nil;
}

void shell_select_clear(uint64_t host) {
    NSView *content = shell_window(host).contentView;
    if (!content) return;
    ShellSelectOverlay *view = find_overlay(content);
    if (view) [view removeFromSuperview];
}

void shell_select_draw(uint64_t host, const SelectBand *bands, size_t count, uint32_t tone, uint64_t dark, uint64_t over) {
    NSView *content = shell_window(host).contentView;
    if (!content) return;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    ShellSelectOverlay *view = find_overlay(content);
    if (!bands || count == 0) {
        if (view) [view removeFromSuperview];
        [CATransaction commit];
        return;
    }
    if (!view) {
        view = [[ShellSelectOverlay alloc] initWithFrame:content.bounds];
        view.wantsLayer = YES;
        view.accessibilityElement = NO;
        view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        view.bands = [NSMutableArray new];
        [content addSubview:view];
    } else if (!NSEqualRects(view.frame, content.bounds)) {
        view.frame = content.bounds;
    }
    view.layer.zPosition = over ? 2.0 : 0.5;

    CGColorRef fill = shell_tint_color(tone, dark ? 0.32 : 0.22);
    size_t used = 0;
    for (size_t i = 0; i < count; i++) {
        const SelectBand *b = &bands[i];
        CGRect r = CGRectMake(b->x, b->y, b->w, b->h);
        if (b->clip_w > 0.0f && b->clip_h > 0.0f) {
            r = CGRectIntersection(r, CGRectMake(b->clip_x, b->clip_y, b->clip_w, b->clip_h));
        }
        if (CGRectIsNull(r) || r.size.width < 0.5 || r.size.height < 0.5) continue;
        CALayer *layer;
        if (used < view.bands.count) {
            layer = view.bands[used];
            layer.hidden = NO;
        } else {
            layer = [CALayer layer];
            layer.cornerRadius = 2.5;
            [view.layer addSublayer:layer];
            [view.bands addObject:layer];
        }
        layer.frame = r;
        layer.backgroundColor = fill;
        used++;
    }
    for (size_t i = used; i < view.bands.count; i++) view.bands[i].hidden = YES;
    CGColorRelease(fill);
    [CATransaction commit];
}

void shell_select_focus(uint64_t host) {
    NSWindow *win = shell_window(host);
    if (win) shell_keys_to_blood(win);
}
