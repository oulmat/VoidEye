// Standalone GUI host check for a logged-in test Mac. Checks only VoidEye's
// own window metadata; no screenshots, simulated events or persistent settings.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#include <stdint.h>
#include <stdio.h>
extern int ve_mac_session(void);
extern int ve_mac_attach(void *view, uint32_t display);
extern int ve_mac_show(void *view);
extern int ve_mac_healthy(void *view);

int main(void) {
    @autoreleasepool {
        if (ve_mac_session() != 0) {
            fprintf(stderr, "BLOCKED: not a logged-in local WindowServer session.\n");
            return 77;
        }
        NSApplication *app = NSApplication.sharedApplication;
        if (![app setActivationPolicy:NSApplicationActivationPolicyAccessory]) {
            fprintf(stderr, "FAIL: cannot select accessory policy.\n");
            return 1;
        }
        [app finishLaunching];
        NSScreen *screen = NSScreen.mainScreen;
        if (!screen) { fprintf(stderr, "BLOCKED: no NSScreen.\n"); return 77; }
        NSWindow *w = [[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,80,40)
            styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
        void *view = (__bridge void *)w.contentView;
        const uint32_t display = [screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
        int rc = ve_mac_attach(view, display);
        if (rc != 0 || w.isVisible) {
            fprintf(stderr, "FAIL: attach must configure hidden (%d).\n", rc); return 1;
        }
        rc = ve_mac_show(view);
        if (rc != 0 || !ve_mac_healthy(view) || w.isKeyWindow || !w.ignoresMouseEvents || !w.isVisible) {
            [w orderOut:nil]; fprintf(stderr, "FAIL: no safe non-key visible attachment (%d).\n", rc); return 1;
        }
        // Exactly this process's test window, never other applications' windows.
        NSArray *own = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionIncludingWindow, (CGWindowID)w.windowNumber));
        NSDictionary *record = own.firstObject;
        NSNumber *reported = record[(__bridge NSString *)kCGWindowLayer];
        BOOL same = reported && reported.integerValue == w.level &&
            w.level > CGWindowLevelForKey(kCGDesktopWindowLevelKey) &&
            w.level < CGWindowLevelForKey(kCGDesktopIconWindowLevelKey);
        pid_t foreground = NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier;
        if (!same || foreground == NSRunningApplication.currentApplication.processIdentifier) {
            [w orderOut:nil]; fprintf(stderr, "FAIL: WindowServer level differs or test window stole focus.\n"); return 1;
        }
        // Wrong but still *lower* level; the safety guard must order out our own window.
        w.level = CGWindowLevelForKey(kCGDesktopWindowLevelKey);
        if (ve_mac_healthy(view) || w.isVisible) {
            [w orderOut:nil]; fprintf(stderr, "FAIL: mismatch didn't withdraw the window.\n"); return 1;
        }
        fprintf(stdout, "PASS: native hidden attach / non-key show / own WindowServer level / fail-closed withdrawal. Screen %u.\n", display);
        return 0;
    }
}
