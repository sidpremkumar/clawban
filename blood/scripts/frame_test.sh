#!/bin/bash
# A frame that has to show at once with the native views isn't covered by the one right before it: shell_slots_place
# (shell/native/slots.m) comes between them, as in `Pane.frame`. Both are put into a layer as Blood does it, and Core Animation
# draws that layer into a picture. No window is ever put on the screen, and Blood isn't in it.
set -euo pipefail
cd "$(dirname "$0")/.."
awk '/^priv fn Pane.frame</ { on = 1 } on && /slots_place\(/ { placed = 1 } on && /\.present\(/ { n++; between = placed } on && /^}/ { on = 0 }
    END { exit !(n == 1 && between) }' shell/loop.blood || { echo "Pane.frame doesn't call Native.slots_place before it shows the frame"; exit 1; }
mkdir -p build
clang -std=c23 -fobjc-arc -Wall -Wextra -Werror -Ishell/native -framework AppKit -framework QuartzCore -framework Metal -x objective-c - \
    shell/native/{moving,slots}.m -o build/frame_test <<'END'
#import "shell.h"
#import <Metal/Metal.h>
void shell_slots_place(uint64_t, const void *, size_t);

static NSWindow *g_window;
static id<MTLCommandBuffer> g_last;
bool shell_keys_to_blood(NSWindow *window) { (void)window; return false; }
NSWindow *shell_window(uint64_t host) { (void)host; return g_window; }
// As Blood's own: 0 once the GPU is done with the last frame.
uint64_t blood_ui_gpu_fence(uint64_t host, uint64_t token) { (void)host, (void)token; return g_last && g_last.status < MTLCommandBufferStatusCompleted; }

static void clear(id<MTLCommandBuffer> work, id<MTLTexture> into, double blue) {
    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture = into;
    pass.colorAttachments[0].loadAction = MTLLoadActionClear;
    pass.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, blue, 1);
    [[work renderCommandEncoderWithDescriptor:pass] endEncoding];
}

// `at_once` is how Blood shows a frame in which a native view moves or a popover goes away.
static void show(CAMetalLayer *layer, id<MTLCommandQueue> queue, bool at_once, double blue) {
    layer.presentsWithTransaction = at_once;
    id<CAMetalDrawable> frame = [layer nextDrawable];
    g_last = [queue commandBuffer];
    clear(g_last, frame.texture, blue);
    if (!at_once) [g_last presentDrawable:frame];
    [g_last commit];
    if (at_once) [g_last waitUntilScheduled], [frame present], [CATransaction flush];
}

int main(void) {
    enum { SIDE = 16, ROUNDS = 20, LOOKS = 5 };
    g_window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 300, 200) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:YES];
    id<MTLDevice> gpu = MTLCreateSystemDefaultDevice();
    id<MTLCommandQueue> queue = [gpu newCommandQueue];
    CAMetalLayer *layer = [CAMetalLayer layer];
    layer.device = gpu, layer.drawableSize = CGSizeMake(2560, 1600), layer.frame = CGRectMake(0, 0, SIDE, SIDE);
    MTLTextureDescriptor *of = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:SIDE height:SIDE mipmapped:NO];
    of.usage = MTLTextureUsageRenderTarget, of.storageMode = MTLStorageModeShared;
    id<MTLTexture> picture = [gpu newTextureWithDescriptor:of];
    CARenderer *eyes = [CARenderer rendererWithMTLTexture:picture options:@{ kCARendererMetalCommandQueue: queue }];
    eyes.layer = layer, eyes.bounds = layer.frame;
    int old = 0;
    for (int i = 0; i < ROUNDS; i++) @autoreleasepool {
        show(layer, queue, false, 0);
        shell_slots_place(1, NULL, 0);
        show(layer, queue, true, 1);
        for (int k = 0; k < LOOKS; k++) {
            CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.017, false);
            [eyes beginFrameAtTime:CACurrentMediaTime() timeStamp:NULL], [eyes addUpdateRect:eyes.bounds], [eyes render], [eyes endFrame];
        }
        id<MTLCommandBuffer> end = [queue commandBuffer];
        [end commit], [end waitUntilCompleted];
        uint8_t pixel[4];
        [picture getBytes:pixel bytesPerRow:SIDE * 4 fromRegion:MTLRegionMake2D(SIDE / 2, SIDE / 2, 1, 1) mipmapLevel:0];
        old += pixel[0] < 128;
    }
    printf("the older frame stayed in %d of %d rounds\n", old, ROUNDS);
    return old > 0;
}
END
build/frame_test
