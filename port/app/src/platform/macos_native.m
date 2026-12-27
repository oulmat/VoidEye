// Compiled only for a macOS target. No screen pixels/windows are enumerated and
// no event taps, accessibility APIs, input injection, login items or private SPI.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <objc/runtime.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include "macos_server_evidence.h"

typedef struct {
    double u, v; // normalized, top-left of this display (not the primary)
    uint8_t valid, down, suppress;
} VESample;

static char veDisplayKey;
static char veLevelKey, veNextRegistryCheckKey, veRevealKey;

@interface VEWindowReveal : NSObject {
@public
    VERevealGate gate;
    double nextProbe;
    BOOL retriedLevel;
}
@end
@implementation VEWindowReveal
@end

static BOOL closeFrame(NSRect a, NSRect b);
static NSRect stagingFrame(NSRect screen) {
    return NSMakeRect(floor(NSMidX(screen)),floor(NSMidY(screen)),1,1);
}

static void withdraw(NSWindow *w, VEWindowReveal *state, int phase) {
    if (state) state->gate.phase=phase;
    w.contentView.hidden=YES;
    w.alphaValue=0;
    [w orderOut:nil];
}

// Called only on the real main event loop; never run a nested AppKit loop
// inside winit. Verify independently with the window still fully transparent.
static BOOL advanceReveal(NSWindow *w, VEWindowReveal *state, double now) {
    if (!state || state->gate.phase<0) return NO;
    if (now<state->nextProbe || !ve_gate_probe_due(&state->gate,now)) return YES;
    int was=state->gate.phase;
    BOOL wasFull=state->gate.full_frame;
    state->nextProbe=now+(was==VE_GATE_VERIFIED ? .25 : .075);
    VEServerEvidence e=ve_server_evidence(w,w.level);
    int next=ve_gate_step(&state->gate,e.obs,now);
    if (next<0) {
        fprintf(stderr,"macOS desktop %s: phase=%d layer=%ld (known=%d expected=%ld) alpha=%g (known=%d): %s\n",
            next==VE_GATE_BLOCKED ? "BLOCKED" : "FAIL",was,(long)e.layer,(int)e.obs.have_layer,
            (long)w.level,e.obs.alpha,(int)e.obs.have_alpha,e.reason);
        withdraw(w,state,next);
        return NO;
    }
    if (was==VE_GATE_HIDDEN && !state->retriedLevel && e.obs.have_layer &&
        !e.obs.layer_matches && e.obs.have_alpha && e.obs.alpha==0) {
        // A hidden window may have acquired its server device at the default
        // level. Reapply once, using only two LOW levels, never normal level.
        // This is permitted only with independently confirmed zero alpha.
        state->retriedLevel=YES;
        const NSInteger target=w.level;
        fprintf(stderr,"macOS transparent staging: observed layer=%ld expected=%ld alpha=0; reapply safe layer once.\n",
            (long)e.layer,(long)target);
        w.level=CGWindowLevelForKey(kCGDesktopWindowLevelKey);
        w.level=target;
        state->nextProbe=now+.2;
        return YES;
    }
    if (was==VE_GATE_HIDDEN && !wasFull && state->gate.full_frame) {
        // The small staging device is proven transparent at the correct
        // server level. Expand only with its native content still hidden.
        // Re-run the proof after the real resize/WindowServer transaction.
        NSScreen *screen=w.screen;
        if (!screen || !w.contentView.hidden || w.alphaValue!=0) {
            withdraw(w,state,VE_GATE_UNSAFE);return NO;
        }
        [w setFrame:screen.frame display:NO];
        if (!closeFrame(w.frame,screen.frame) || !w.contentView.hidden ||
            w.alphaValue!=0 || w.isKeyWindow || NSApp.isActive) {
            withdraw(w,state,VE_GATE_UNSAFE);return NO;
        }
        state->nextProbe=state->gate.not_before;
        fprintf(stderr,"macOS desktop: tiny transparent layer verified; expanding hidden content and checking again.\n");
        return YES;
    }
    if (was==VE_GATE_HIDDEN && next==VE_GATE_REVEALING) {
        // Two separate snapshots agreed on exact layer AND transparent alpha.
        // Keep checking layer after the opacity change, with no grace period.
        w.alphaValue=1;
        fprintf(stderr,"macOS desktop: independently verified transparent desktop layer; committing opacity.\n");
        // Immediately verify the server has not changed the layer.
        state->nextProbe=0;
        return advanceReveal(w,state,now);
    }
    if (was==VE_GATE_REVEALING && next==VE_GATE_VERIFIED) {
        // Only now expose the drawable view: until this point neither the
        // default backing layer nor a GPU frame could cover desktop content.
        w.contentView.hidden=NO;
        fprintf(stderr,"macOS desktop: independent layer and opaque commit verified.\n");
        state->nextProbe=0;
        return advanceReveal(w,state,now);
    }
    return YES;
}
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
static BOOL safeWindow(NSWindow *w, NSScreen *target, BOOL fullFrame) {
    NSInteger level;
    return w && target && safeLevel(&level) && w.level == level && w.ignoresMouseEvents
        && (w.collectionBehavior & veBehavior) == veBehavior
        && !(w.styleMask & NSWindowStyleMaskTitled) &&
        closeFrame(w.frame,fullFrame ? target.frame : stagingFrame(target.frame));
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
            w.alphaValue = 0;
            w.animationBehavior = NSWindowAnimationBehaviorNone;
            w.opaque = NO;
            w.backgroundColor = NSColor.clearColor;
            w.collectionBehavior = veBehavior; // Not full-screen auxiliary: never cover full-screen apps.
            w.level = level;
            [w setFrame:screen.frame display:NO];
            if (!safeWindow(w, screen, YES) || w.isKeyWindow || w.isVisible || w.alphaValue!=0) {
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
            if (ve_mac_session() != 0 || !safeWindow(w, screen, YES) || w.isKeyWindow ||
                NSApp.isActive || w.alphaValue!=0) return 7;
            VEWindowReveal *state=[VEWindowReveal new];
            const double now=NSProcessInfo.processInfo.systemUptime;
            state->gate=ve_gate_begin(now);
            state->nextProbe=state->gate.not_before;
            objc_setAssociatedObject(w,&veRevealKey,state,OBJC_ASSOCIATION_RETAIN_NONATOMIC);
            if (!w.contentView) {withdraw(w,state,VE_GATE_UNSAFE);return 8;}
            w.contentView.hidden=YES;
            [w setFrame:stagingFrame(screen.frame) display:NO];
            // Even if the server would initially use its default layer and
            // opacity, this staging window is 1 point square and contentless.
            if (!safeWindow(w,screen,NO) || !w.contentView.hidden || w.alphaValue!=0) {
                withdraw(w,state,VE_GATE_UNSAFE);return 8;
            }
            // Do NOT use makeKeyAndOrderFront, activateIgnoringOtherApps, native fullscreen
            // or normal/floating levels. Order only within the validated desktop level.
            [w orderFrontRegardless];
            if (!w.isVisible || w.isKeyWindow || !safeWindow(w, screen, NO) ||
                ![w.screen.deviceDescription[@"NSScreenNumber"] isEqualToNumber:display]) {
                withdraw(w,state,VE_GATE_UNSAFE);
                return 8;
            }
            if (NSApp.isActive || w.alphaValue!=0 || !w.contentView.hidden) {
                withdraw(w,state,VE_GATE_UNSAFE); return 8;
            }
            // No synchronous WindowServer query here: the actual event loop
            // must process ordering and frame/alpha changes first.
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
            VEWindowReveal *state = w ? objc_getAssociatedObject(w, &veRevealKey) : nil;
            NSScreen *screen = w.screen;
            if (!state || state->gate.phase<0) return 0;
            const double expectedAlpha=state->gate.phase==VE_GATE_HIDDEN ? 0 : 1;
            BOOL valid = w && wanted && level && w.isVisible && !w.isKeyWindow && !NSApp.isActive &&
                w.ignoresMouseEvents && w.level == level.integerValue &&
                w.alphaValue==expectedAlpha &&
                w.contentView && w.contentView.hidden==(state->gate.phase!=VE_GATE_VERIFIED) &&
                [screen.deviceDescription[@"NSScreenNumber"] isEqualToNumber:wanted] &&
                closeFrame(w.frame,state->gate.full_frame ? screen.frame : stagingFrame(screen.frame));
            const double now = NSProcessInfo.processInfo.systemUptime;
            NSNumber *next = valid ? objc_getAssociatedObject(w, &veNextRegistryCheckKey) : nil;
            if (valid && now >= next.doubleValue) {
                valid = NSApp.activationPolicy == NSApplicationActivationPolicyAccessory &&
                    ve_mac_session() == 0 && screenWithID(wanted.unsignedIntValue) &&
                    safeWindow(w, screen,state->gate.full_frame);
                objc_setAssociatedObject(w, &veNextRegistryCheckKey, @(now + 1), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
            }
            if (!valid) {
                withdraw(w,state,VE_GATE_UNSAFE);
                return 0;
            }
            return advanceReveal(w,state,now) ? 1 : 0;
        } @catch (NSException *exception) {
            (void)exception;
            [w orderOut:nil];
            return 0;
        }
    }
}

// 1/2 = transparent/pending commit; 3 = independent safe visible commit;
// -1 observed failure; -2 absent independent evidence; 0 not staged.
int ve_mac_reveal_state(void *handle) {
    if (![NSThread isMainThread]) return VE_GATE_UNSAFE;
    @autoreleasepool {
        @try {
            NSWindow *w=((__bridge NSView *)handle).window;
            VEWindowReveal *state=w ? objc_getAssociatedObject(w,&veRevealKey) : nil;
            return state ? state->gate.phase : 0;
        } @catch (NSException *exception) {
            (void)exception;
            return VE_GATE_UNSAFE;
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
            VEWindowReveal *state=w ? objc_getAssociatedObject(w,&veRevealKey) : nil;
            if (!state || state->gate.phase!=VE_GATE_VERIFIED) return;
            NSNumber *wanted = w ? objc_getAssociatedObject(w, &veDisplayKey) : nil;
            if (!w || !wanted || !w.isVisible) return;
            NSScreen *screen = w.screen;
            if (!screen || ![screen.deviceDescription[@"NSScreenNumber"] isEqualToNumber:wanted]
                || !w.ignoresMouseEvents || w.isKeyWindow) {
                // A disconnected screen must not turn the old wallpaper into an
                // overlay on another monitor. The app can rebuild on display changes.
                withdraw(w,state,VE_GATE_UNSAFE);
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
