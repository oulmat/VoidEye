// Compiled only for a macOS target. No screen pixels/windows are enumerated and
// no event taps, accessibility APIs, input injection, login items or private SPI.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <objc/runtime.h>
#include <math.h>
#include <stdint.h>

typedef struct {
    double u, v; // normalized, top-left of this display (not the primary)
    uint8_t valid, down, suppress;
} VESample;

static char veDisplayKey;
static char veLevelKey, veNextRegistryCheckKey;
static const NSWindowCollectionBehavior veBehavior =
    NSWindowCollectionBehaviorCanJoinAllSpaces |
    NSWindowCollectionBehaviorStationary |
    NSWindowCollectionBehaviorIgnoresCycle;

int ve_mac_session(void) {
    // Can run before the event loop: do not instantiate or activate NSApplication.
    CFDictionaryRef session = CGSessionCopyCurrentDictionary();
    if (!session) return 1;
    const Boolean console = CFDictionaryGetValue(session, kCGSessionOnConsoleKey) == kCFBooleanTrue;
    const Boolean logged = CFDictionaryGetValue(session, kCGSessionLoginDoneKey) == kCFBooleanTrue;
    CFRelease(session);
    uint32_t count = 0;
    return (console && logged && CGGetActiveDisplayList(0, NULL, &count) == kCGErrorSuccess && count) ? 0 : 1;
}

static NSScreen *screenWithID(CGDirectDisplayID display) {
    if (!display || !CGDisplayIsOnline(display) || !CGDisplayIsActive(display)) return nil;
    for (NSScreen *screen in NSScreen.screens) {
        NSNumber *number = screen.deviceDescription[@"NSScreenNumber"];
        if (number && number.unsignedIntValue == display) return screen;
    }
    return nil;
}
static BOOL safeLevel(NSInteger *level) {
    const NSInteger desktop = CGWindowLevelForKey(kCGDesktopWindowLevelKey);
    const NSInteger icons = CGWindowLevelForKey(kCGDesktopIconWindowLevelKey);
    if (desktop + 1 >= icons || icons > CGWindowLevelForKey(kCGNormalWindowLevelKey)) return NO;
    *level = desktop + 1;
    return YES;
}
static BOOL closeFrame(NSRect a, NSRect b) {
    // Subpoint rounding on scaled modes is fine, but a menu-bar-sized gap is not.
    return fabs(a.origin.x - b.origin.x) <= .51 && fabs(a.origin.y - b.origin.y) <= .51
        && fabs(a.size.width - b.size.width) <= .51 && fabs(a.size.height - b.size.height) <= .51;
}
static BOOL safeWindow(NSWindow *w, NSScreen *target) {
    NSInteger level;
    return w && target && safeLevel(&level) && w.level == level && w.ignoresMouseEvents
        && (w.collectionBehavior & veBehavior) == veBehavior
        && !(w.styleMask & NSWindowStyleMaskTitled) && closeFrame(w.frame, target.frame);
}

int ve_mac_attach(void *handle, uint32_t display) {
    if (![NSThread isMainThread]) return 2;
    @autoreleasepool {
        NSWindow *w = nil;
        @try {
            NSView *view = (__bridge NSView *)handle;
            w = view.window;
            if (NSApp.activationPolicy != NSApplicationActivationPolicyAccessory) return 3;
            if (!w || w.isVisible || (w.styleMask & NSWindowStyleMaskTitled)) return 4;
            if (ve_mac_session() != 0) return 1;
            NSScreen *screen = screenWithID(display);
            if (!screen) return 5;
            NSInteger level;
            if (!safeLevel(&level)) return 6;
            w.ignoresMouseEvents = YES;
            w.acceptsMouseMovedEvents = NO;
            w.hasShadow = NO;
            w.hidesOnDeactivate = NO;
            w.excludedFromWindowsMenu = YES;
            w.collectionBehavior = veBehavior; // Not full-screen auxiliary: never cover full-screen apps.
            w.level = level;
            [w setFrame:screen.frame display:NO];
            if (!safeWindow(w, screen) || w.isKeyWindow || w.isVisible) {
                [w orderOut:nil];
                return 7;
            }
            objc_setAssociatedObject(w, &veDisplayKey, @(display), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
            objc_setAssociatedObject(w, &veLevelKey, @(level), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
            return 0;
        } @catch (NSException *exception) {
            (void)exception;
            [w orderOut:nil];
            return 9;
        }
    }
}

int ve_mac_show(void *handle) {
    if (![NSThread isMainThread]) return 2;
    @autoreleasepool {
        NSWindow *w = nil;
        @try {
            NSView *view = (__bridge NSView *)handle;
            w = view.window;
            NSNumber *display = w ? objc_getAssociatedObject(w, &veDisplayKey) : nil;
            NSScreen *screen = display ? screenWithID(display.unsignedIntValue) : nil;
            if (ve_mac_session() != 0 || !safeWindow(w, screen) || w.isKeyWindow) return 7;
            // Do NOT use makeKeyAndOrderFront, activateIgnoringOtherApps, native fullscreen
            // or normal/floating levels. Order only within the validated desktop level.
            [w orderFrontRegardless];
            if (!w.isVisible || w.isKeyWindow || !safeWindow(w, screen) ||
                ![w.screen.deviceDescription[@"NSScreenNumber"] isEqualToNumber:display]) {
                [w orderOut:nil];
                return 8;
            }
            return 0;
        } @catch (NSException *exception) {
            (void)exception;
            [w orderOut:nil];
            return 9;
        }
    }
}

int ve_mac_healthy(void *handle) {
    if (![NSThread isMainThread]) return 0;
    @autoreleasepool {
        NSWindow *w = nil;
        @try {
            NSView *view = (__bridge NSView *)handle;
            w = view.window;
            NSNumber *wanted = w ? objc_getAssociatedObject(w, &veDisplayKey) : nil;
            NSNumber *level = w ? objc_getAssociatedObject(w, &veLevelKey) : nil;
            NSScreen *screen = w.screen;
            BOOL valid = w && wanted && level && w.isVisible && !w.isKeyWindow &&
                w.ignoresMouseEvents && w.level == level.integerValue &&
                [screen.deviceDescription[@"NSScreenNumber"] isEqualToNumber:wanted] &&
                closeFrame(w.frame, screen.frame);
            const double now = NSProcessInfo.processInfo.systemUptime;
            NSNumber *next = valid ? objc_getAssociatedObject(w, &veNextRegistryCheckKey) : nil;
            if (valid && now >= next.doubleValue) {
                valid = NSApp.activationPolicy == NSApplicationActivationPolicyAccessory &&
                    ve_mac_session() == 0 && screenWithID(wanted.unsignedIntValue) && safeWindow(w, screen);
                objc_setAssociatedObject(w, &veNextRegistryCheckKey, @(now + 1), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
            }
            if (!valid) [w orderOut:nil];
            return valid ? 1 : 0;
        } @catch (NSException *exception) {
            (void)exception;
            [w orderOut:nil];
            return 0;
        }
    }
}

void ve_mac_poll(void *handle, VESample *out) {
    if (!out) return;
    *out = (VESample){.suppress = 1};
    if (![NSThread isMainThread]) return;
    @autoreleasepool {
        @try {
            NSView *view = (__bridge NSView *)handle;
            NSWindow *w = view.window;
            NSNumber *wanted = w ? objc_getAssociatedObject(w, &veDisplayKey) : nil;
            if (!w || !wanted || !w.isVisible) return;
            NSScreen *screen = w.screen;
            if (!screen || ![screen.deviceDescription[@"NSScreenNumber"] isEqualToNumber:wanted]
                || !w.ignoresMouseEvents || w.isKeyWindow) {
                // A disconnected screen must not turn the old wallpaper into an
                // overlay on another monitor. The app can rebuild on display changes.
                [w orderOut:nil];
                return;
            }
            NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
            if (!front || [front.bundleIdentifier isEqualToString:@"com.apple.loginwindow"]) return;
            // Current state only (not the event stream). OS-filtered/missing state produces no click.
            out->down = (NSEvent.pressedMouseButtons & 1u) != 0;
            const NSRect frame = screen.frame;
            const NSPoint mouse = NSEvent.mouseLocation; // Cocoa global points, origin lower-left
            if (frame.size.width <= 0 || frame.size.height <= 0) return;
            const double u = (mouse.x - NSMinX(frame)) / frame.size.width;
            const double v = (NSMaxY(frame) - mouse.y) / frame.size.height;
            if (!(u >= 0 && u < 1 && v >= 0 && v < 1)) return;
            out->u = u; out->v = v; out->valid = 1;
            NSRunningApplication *me = NSRunningApplication.currentApplication;
            if (front.processIdentifier == me.processIdentifier) return;
            if (me.bundleIdentifier && [me.bundleIdentifier isEqual:front.bundleIdentifier]) return;
            // CLI builds may have no bundle ID. Unknown executable identity -> no clicks.
            if (!me.executableURL || !front.executableURL || [me.executableURL isEqual:front.executableURL]) return;
            out->suppress = 0;
        } @catch (NSException *exception) {
            (void)exception;
            *out = (VESample){.suppress = 1};
        }
    }
}
