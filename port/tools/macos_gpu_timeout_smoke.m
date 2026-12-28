// Public CAMetalLayer timeout regression with only test-owned NSViews.
// No windows, device, pointer input, activation or system state changes.
#import <AppKit/AppKit.h>
#import <QuartzCore/CAMetalLayer.h>
#include <stdio.h>
extern int ve_mac_enable_drawable_timeout(void *handle);

int main(void) {
    @autoreleasepool {
        if (@available(macOS 10.13, *)) {
            NSView *view=[[NSView alloc] initWithFrame:NSMakeRect(0,0,8,8)];
            view.wantsLayer=YES;
            CAMetalLayer *metal=[CAMetalLayer layer];
            metal.allowsNextDrawableTimeout=NO;
            view.layer=metal;
            void *handle=(__bridge void *)view;
            if (ve_mac_enable_drawable_timeout(handle)!=0 || !metal.allowsNextDrawableTimeout) {
                fputs("FAIL: root CAMetalLayer timeout not enabled\n",stderr);return 1;
            }
            CALayer *root=[CALayer layer];
            view.layer=root;
            if (ve_mac_enable_drawable_timeout(handle)!=3) {
                fputs("FAIL: missing Metal layer not distinguished\n",stderr);return 1;
            }
            CAMetalLayer *first=[CAMetalLayer layer];
            first.allowsNextDrawableTimeout=NO;
            [root addSublayer:first];
            if (ve_mac_enable_drawable_timeout(handle)!=0 || !first.allowsNextDrawableTimeout) {
                fputs("FAIL: owned direct Metal sublayer timeout not enabled\n",stderr);return 1;
            }
            // WGPU reconfigure explicitly resets it to false. Verify again.
            first.allowsNextDrawableTimeout=NO;
            if (ve_mac_enable_drawable_timeout(handle)!=0 || !first.allowsNextDrawableTimeout) return 1;
            first.allowsNextDrawableTimeout=NO;
            CAMetalLayer *second=[CAMetalLayer layer];
            second.allowsNextDrawableTimeout=NO;
            [root addSublayer:second];
            if (ve_mac_enable_drawable_timeout(handle)!=6 ||
                first.allowsNextDrawableTimeout || second.allowsNextDrawableTimeout) {
                fputs("FAIL: ambiguous layer hierarchy was modified\n",stderr);return 1;
            }
            puts("PASS: public Metal drawable timeout, root/direct layer, reconfigure and missing/ambiguous ownership.");
            return 0;
        }
        fputs("FAIL: supported Metal timeout API unavailable\n",stderr);return 1;
    }
}
