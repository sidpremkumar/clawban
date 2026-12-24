#!/bin/bash
# A frame that has to show at once with the native views isn't covered by the one right before it: shell_frame_out
# (shell/native/frame.m) comes between them, as in `Pane.frame`. Both are put into a layer as Blood does it, and Core Animation
# draws that layer into a picture. No window is ever put on the screen, and Blood isn't in it.
set -euo pipefail
cd "$(dirname "$0")/.."
awk '/^(priv )?fn Pane.frame</ { on = 1 } on && /Native.frame_out\(/ { out = 1 } on && /\.present\(/ { n++; between = out } on && /^}/ { on = 0 }
    END { exit !(n == 1 && between) }' shell/loop.blood || { echo "Pane.frame doesn't call Native.frame_out before it shows the frame"; exit 1; }
mkdir -p build
clang -std=c23 -fobjc-arc -Wall -Wextra -Werror -Ishell/native -framework AppKit -framework QuartzCore -framework Metal -x objective-c - \
    shell/native/frame.m -o build/frame_test <<'END'
#import "shell.h"
#import <Metal/Metal.h>
uint64_t shell_frame_out(uint64_t);

enum { SIDE = 16 };
static bool g_hangs;
static id<MTLCommandBuffer> g_last;
// As Blood's own: 0 once the GPU is done with the last frame.
uint64_t blood_ui_gpu_fence(uint64_t host, uint64_t token) { (void)host, (void)token; return g_hangs || g_last.status < MTLCommandBufferStatusCompleted; }

static void clear(id<MTLCommandBuffer> work, id<MTLTexture> into, double blue) {
    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture = into;
    pass.colorAttachments[0].loadAction = MTLLoadActionClear;
    pass.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, blue, 1);
    [[work renderCommandEncoderWithDescriptor:pass] endEncoding];
}

// `at_once` is how Blood shows a frame in which a native view moves, or its front view comes or goes.
static void show(CAMetalLayer *layer, id<MTLCommandQueue> queue, bool at_once, double blue) {
    layer.presentsWithTransaction = at_once;
    id<CAMetalDrawable> frame = [layer nextDrawable];
    g_last = [queue commandBuffer];
    clear(g_last, frame.texture, blue);
    if (!at_once) [g_last presentDrawable:frame];
    [g_last commit];
    if (at_once) [g_last waitUntilScheduled], [frame present], [CATransaction flush];
}

static CAMetalLayer *layer_on(id<MTLDevice> gpu) {
    CAMetalLayer *layer = [CAMetalLayer layer];
    layer.device = gpu, layer.drawableSize = CGSizeMake(2560, 1600), layer.frame = CGRectMake(0, 0, SIDE, SIDE);
    return layer;
}

int main(void) {
    enum { ROUNDS = 20, LOOKS = 5 };
    id<MTLDevice> gpu = MTLCreateSystemDefaultDevice();
    id<MTLCommandQueue> queue = [gpu newCommandQueue];
    // What nobody shows, as in a hidden window or on a display that sleeps, gets out too.
    CAMetalLayer *hidden = layer_on(gpu), *layer = layer_on(gpu);
    show(hidden, queue, false, 0);
    bool alone = false;
    // A busy GPU may take longer than one wait.
    for (int i = 0; i < 200 && !alone; i++) alone = shell_frame_out(1);
    MTLTextureDescriptor *of = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:SIDE height:SIDE mipmapped:NO];
    of.usage = MTLTextureUsageRenderTarget, of.storageMode = MTLStorageModeShared;
    id<MTLTexture> picture = [gpu newTextureWithDescriptor:of];
    CARenderer *eyes = [CARenderer rendererWithMTLTexture:picture options:@{ kCARendererMetalCommandQueue: queue }];
    eyes.layer = layer, eyes.bounds = layer.frame;
    int old[2] = {0}, told = 0;
    double longest = 0;
    // In the second half the GPU never says it is done, and a frame is still on its way. There the loop shows the new one again.
    for (int i = 0; i < 2 * ROUNDS; i++) @autoreleasepool {
        g_hangs = i >= ROUNDS;
        show(layer, queue, false, 0);
        double start = CACurrentMediaTime();
        bool out = shell_frame_out(1);
        longest = MAX(longest, CACurrentMediaTime() - start), told += g_hangs && !out;
        if (g_hangs) show(layer, queue, false, 0);
        show(layer, queue, true, 1);
        if (!out) show(layer, queue, false, 1);
        for (int k = 0; k < LOOKS; k++) {
            CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.017, false);
            [eyes beginFrameAtTime:CACurrentMediaTime() timeStamp:NULL], [eyes addUpdateRect:eyes.bounds], [eyes render], [eyes endFrame];
        }
        id<MTLCommandBuffer> end = [queue commandBuffer];
        [end commit], [end waitUntilCompleted];
        uint8_t pixel[4];
        [picture getBytes:pixel bytesPerRow:SIDE * 4 fromRegion:MTLRegionMake2D(SIDE / 2, SIDE / 2, 1, 1) mipmapLevel:0];
        old[g_hangs] += pixel[0] < 128;
    }
    printf("the older frame stayed in %d of %d rounds, and in %d when the GPU hangs; the longest wait took %.0f ms; unseen it got out: %s\n",
        old[0], ROUNDS, old[1], longest * 1000, alone ? "yes" : "no");
    return !(!old[0] && !old[1] && told == ROUNDS && longest < 0.5 && alone);
}
END
build/frame_test
