// Public QuartzCore property; applies only to the application's borrowed view.
// WGPU 24's Metal configure disables the default drawable timeout, so
// nextDrawable can otherwise block the main loop indefinitely when occluded.
#import <AppKit/AppKit.h>
#import <QuartzCore/CAMetalLayer.h>

int ve_mac_enable_drawable_timeout(void *handle) {
    if (![NSThread isMainThread]) return 2;
    @autoreleasepool {
        @try {
            NSView *view=(__bridge NSView *)handle;
            CALayer *root=view.layer;
            if (!root) return 3;
            CAMetalLayer *metal=nil;
            if ([root isKindOfClass:CAMetalLayer.class]) {
                metal=(CAMetalLayer *)root;
            } else {
                // Pinned wgpu-hal creates precisely one direct Metal sublayer
                // for a layer-backed AppKit view. Do not visit other views,
                // other windows or arbitrary layer hierarchies.
                for (CALayer *layer in root.sublayers) {
                    if ([layer isKindOfClass:CAMetalLayer.class]) {
                        if (metal) return 6; // ambiguous owner tree
                        metal=(CAMetalLayer *)layer;
                    }
                }
            }
            if (!metal) return 3;
            if (@available(macOS 10.13, *)) {
                if (![metal respondsToSelector:@selector(setAllowsNextDrawableTimeout:)]) return 4;
                if (!metal.allowsNextDrawableTimeout) metal.allowsNextDrawableTimeout=YES;
                return metal.allowsNextDrawableTimeout ? 0 : 4;
            }
            return 4;
        } @catch (NSException *exception) {
            (void)exception;
            return 5;
        }
    }
}
