// Compiled only for a macOS target. No screen pixels/windows are enumerated and
// no event taps, accessibility APIs, input injection, login items or private SPI.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <objc/runtime.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdarg.h>
#include <string.h>
#include "macos_server_evidence.h"

typedef struct {
    double u, v; // normalized, top-left of this display (not the primary)
    uint8_t valid, down, suppress;
} VESample;

static char veDisplayKey;
static char veLevelKey, veNextRegistryCheckKey, veRevealKey;
static VEStartupVisibility veStartup;
static NSString *const veSettingsBundle = @"io.github.oulmat.voideye";
static NSString *const veWallpaperBundle = @"io.github.oulmat.voideye.wallpaper";

@interface VEWindowReveal : NSObject {
@public
    VERevealGate gate;
    double nextProbe;
    BOOL retriedLevel;
    BOOL lastOrderedOut;
    BOOL orderAttempted;
    char failure[512];
}
@end
@implementation VEWindowReveal
@end

static BOOL noWallpaperFocus(void) {
    NSRunningApplication *front=NSWorkspace.sharedWorkspace.frontmostApplication;
    return !NSApp.isActive && !NSRunningApplication.currentApplication.isActive && !NSApp.keyWindow &&
        (!front || front.processIdentifier!=getpid());
}

// The caller must first check all own windows (or prove there are none).
// Apple's documented unhideWithoutActivation restores this process's windows
// without activation. Never use unhide: (which activates) or a global hook.
static BOOL requestInitialUnhide(BOOL safe,double now,BOOL eventLoopTick) {
    if (!NSApp.isHidden) {
        ve_startup_observe_unhidden(&veStartup);
        return YES;
    }
    const int action=ve_startup_hidden(&veStartup,safe && noWallpaperFocus(),now,eventLoopTick);
    if (action==VE_UNHIDE_REFUSE) return NO;
    if (action==VE_UNHIDE_REQUEST) {
        // Every existing window has already been checked as tiny and fully
        // transparent, and none has begun opacity commit. Discard old proof.
        for (NSWindow *w in NSApp.windows) {
            VEWindowReveal *state=objc_getAssociatedObject(w,&veRevealKey);
            if (state) {
                if (!ve_gate_order_transition(&state->gate,now)) {
                    ve_startup_disarm(&veStartup);
                    return NO;
                }
                state->nextProbe=fmax(state->nextProbe,state->gate.not_before);
            }
        }
        [NSApp unhideWithoutActivation];
        fprintf(stderr,"macOS desktop: startup application was hidden; requested one nonactivating unhide (prepared windows=%lu).\n",
            (unsigned long)NSApp.windows.count);
    }
    if (!noWallpaperFocus()) {
        ve_startup_disarm(&veStartup);
        return NO;
    }
    if (!NSApp.isHidden) ve_startup_observe_unhidden(&veStartup);
    return YES;
}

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
// Keep the first cause, including details needed on a different physical
// Mac. Do not lose it when Rust tears down the window or poll runs again.
static BOOL rejectWindow(NSWindow *w, VEWindowReveal *state, int phase, const char *format, ...) {
    char reason[512]={0};
    va_list args;
    va_start(args,format);
    vsnprintf(reason,sizeof(reason),format,args);
    va_end(args);
    if (state && !state->failure[0])
        snprintf(state->failure,sizeof(state->failure),"%s",reason);
    fprintf(stderr,"macOS attachment %s: %s\n",phase==VE_GATE_BLOCKED ? "BLOCKED" : "FAIL",reason);
    withdraw(w,state,phase);
    return NO;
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
        return rejectWindow(w,state,next,
            "WindowServer phase=%d layer=%ld (known=%d expected=%ld) alpha=%g (known=%d): %s",
            was,(long)e.layer,(int)e.obs.have_layer,(long)w.level,e.obs.alpha,(int)e.obs.have_alpha,e.reason);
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
            return rejectWindow(w,state,VE_GATE_UNSAFE,
                "before expansion: screen=%d hidden=%d alpha=%g",screen!=nil,w.contentView.hidden,w.alphaValue);
        }
        [w setFrame:screen.frame display:NO];
        if (!closeFrame(w.frame,screen.frame) || !w.contentView.hidden ||
            w.alphaValue!=0 || w.isKeyWindow || NSApp.isActive) {
            return rejectWindow(w,state,VE_GATE_UNSAFE,
                "after expansion: frame=(%g,%g %gx%g) target=(%g,%g %gx%g) hidden=%d alpha=%g key=%d active=%d",
                w.frame.origin.x,w.frame.origin.y,w.frame.size.width,w.frame.size.height,
                screen.frame.origin.x,screen.frame.origin.y,screen.frame.size.width,screen.frame.size.height,
                w.contentView.hidden,w.alphaValue,w.isKeyWindow,NSApp.isActive);
        }
        state->nextProbe=state->gate.not_before;
        fprintf(stderr,"macOS desktop: tiny transparent layer verified; expanding hidden content and checking again.\n");
        return YES;
    }
    if (was==VE_GATE_HIDDEN && next==VE_GATE_REVEALING) {
        // From this point NO application-wide unhide may ever be automatic.
        ve_startup_disarm(&veStartup);
        if (!noWallpaperFocus())
            return rejectWindow(w,state,VE_GATE_UNSAFE,"wallpaper agent acquired foreground before opacity commit");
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
        state->nextProbe=0;
        if (!advanceReveal(w,state,now)) return NO;
        fprintf(stderr,"macOS desktop: independent layer and opaque commit verified.\n");
        return YES;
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
// The patched Winit wallpaper event loop sends NO activation request and
// starts directly as Accessory. Its packaged helper is a distinct LSUIElement
// app, not the already-active settings bundle. Never switch from Prohibited
// during normal startup (an old activation request might survive the change).
int ve_mac_prepare_wallpaper_app(void) {
    if (![NSThread isMainThread]) return 2;
    @autoreleasepool {
        @try {
            if (!NSApp || !noWallpaperFocus()) return 11;
            if (NSApp.activationPolicy!=NSApplicationActivationPolicyAccessory) return 3;
            NSString *bundle=NSBundle.mainBundle.bundleIdentifier;
            NSString *registered=NSRunningApplication.currentApplication.bundleIdentifier;
            // Unbundled development builds are allowed; a packaged settings
            // process must delegate to the dedicated background executable.
            if (bundle.length && (![bundle isEqualToString:veWallpaperBundle] ||
                ![registered isEqualToString:veWallpaperBundle])) {
                fprintf(stderr,"macOS wallpaper runtime: unexpected packaged launch identity (bundle=%s, LaunchServices=%s)\n",
                    bundle.UTF8String,registered.length ? registered.UTF8String : "missing");
                return 13;
            }
            ve_startup_prepare(&veStartup, !bundle.length || [bundle isEqualToString:veWallpaperBundle]);
            fprintf(stderr,"macOS wallpaper runtime: launch bundle=%s, LaunchServices=%s, accessory/no-activation (own=%d foreground=%d)\n",
                bundle.length ? bundle.UTF8String : "unbundled",
                registered.length ? registered.UTF8String : "unbundled",(int)getpid(),
                (int)NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier);
            if (!noWallpaperFocus()) return 11;
            // Prefer clearing the launch-hidden application before creating
            // ANY NSWindow. If AppKit has internal windows or the hidden
            // transition arrives later, defer to guarded tiny staging.
            if (NSApp.isHidden && NSApp.windows.count==0) {
                if (!requestInitialUnhide(YES,NSProcessInfo.processInfo.systemUptime,NO)) return 12;
            }
            return noWallpaperFocus() ? 0 : 11;
        } @catch (NSException *exception) {
            (void)exception;
            return 9;
        }
    }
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
static BOOL allStartupWindowsSafe(double now) {
    // Enumerate only windows owned by our NSApplication, never desktop-wide
    // WindowServer metadata. An unknown window makes unhide unsafe.
    if (!noWallpaperFocus() || NSApp.activationPolicy!=NSApplicationActivationPolicyAccessory ||
        ve_mac_session()!=0 || NSApp.windows.count==0) return NO;
    for (NSWindow *w in NSApp.windows) {
        NSNumber *display=objc_getAssociatedObject(w,&veDisplayKey);
        NSNumber *level=objc_getAssociatedObject(w,&veLevelKey);
        VEWindowReveal *state=objc_getAssociatedObject(w,&veRevealKey);
        NSScreen *screen=display ? screenWithID(display.unsignedIntValue) : nil;
        NSNumber *actual=w.screen.deviceDescription[@"NSScreenNumber"];
        if (!display || !level || !safeWindow(w,screen,NO) ||
            (actual && ![actual isEqualToNumber:display]) || w.level!=level.integerValue ||
            w.isMiniaturized || w.isKeyWindow || w.alphaValue!=0 || !w.contentView || !w.contentView.hidden)
            return NO;
        if (state && (state->gate.phase!=VE_GATE_HIDDEN || state->gate.full_frame ||
            state->gate.seen_hidden_mismatch ||
            now>=state->gate.deadline)) return NO;
    }
    return YES;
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
            // Prepare EVERY selected output before ordering or any application
            // unhide. Even a multi-display unhide can restore only tiny,
            // contentless, alpha-zero wallpaper windows.
            if (!w.contentView) return 7;
            w.contentView.hidden=YES;
            [w setFrame:stagingFrame(screen.frame) display:NO];
            if (!safeWindow(w, screen, NO) || w.isKeyWindow || NSApp.isActive ||
                w.isVisible || w.alphaValue!=0 || !w.contentView.hidden) {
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
            if (ve_mac_session() != 0 || !safeWindow(w, screen, NO) || w.isKeyWindow ||
                NSApp.isActive || w.alphaValue!=0 || !w.contentView || !w.contentView.hidden) return 7;
            VEWindowReveal *state=[VEWindowReveal new];
            const double now=NSProcessInfo.processInfo.systemUptime;
            state->gate=ve_gate_begin(now);
            state->nextProbe=state->gate.not_before;
            objc_setAssociatedObject(w,&veRevealKey,state,OBJC_ASSOCIATION_RETAIN_NONATOMIC);
            if (NSApp.isHidden) {
                if (!requestInitialUnhide(allStartupWindowsSafe(now),now,NO) || !allStartupWindowsSafe(now)) {
                    rejectWindow(w,state,VE_GATE_UNSAFE,"initial application hidden: nonactivating startup unhide refused (used=%d completed=%d)",
                        veStartup.requested,veStartup.completed);
                    return 12;
                }
                // If asynchronous, leave the tiny window un-ordered until
                // the application's hidden flag clears. health() continues.
                if (NSApp.isHidden) return 0;
            } else {
                ve_startup_observe_unhidden(&veStartup);
            }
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
            state->orderAttempted=YES;
            NSNumber *orderedDisplay=w.screen.deviceDescription[@"NSScreenNumber"];
            if (w.isKeyWindow || !safeWindow(w, screen, NO) ||
                (orderedDisplay && ![orderedDisplay isEqualToNumber:display])) {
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
        VEWindowReveal *state = nil;
        @try {
            NSView *view = (__bridge NSView *)handle;
            w = view.window;
            NSNumber *wanted = w ? objc_getAssociatedObject(w, &veDisplayKey) : nil;
            NSNumber *level = w ? objc_getAssociatedObject(w, &veLevelKey) : nil;
            state = w ? objc_getAssociatedObject(w, &veRevealKey) : nil;
            NSScreen *screen = w.screen;
            if (!state || state->gate.phase<0) return 0;
            const int phase=state->gate.phase;
            const double expectedAlpha=state->gate.phase==VE_GATE_HIDDEN ? 0 : 1;
            const BOOL wantHidden=phase!=VE_GATE_VERIFIED;
            if (!w || !wanted || !level)
                return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d missing native attachment identity",phase);
            if (w.isKeyWindow || NSApp.isActive)
                return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d wallpaper child acquired focus (key=%d active=%d)",phase,w.isKeyWindow,NSApp.isActive);
            const BOOL orderedOut=!w.isVisible;
            const BOOL appHidden=NSApp.isHidden;
            if ((orderedOut || appHidden) && phase!=VE_GATE_HIDDEN)
                return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d AppKit ordered the revealed wallpaper window out",phase);
            if (!w.ignoresMouseEvents)
                return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d AppKit click-through disabled unexpectedly",phase);
            if (w.level!=level.integerValue)
                return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d AppKit layer=%ld expected=%ld",phase,(long)w.level,(long)level.integerValue);
            if (w.alphaValue!=expectedAlpha)
                return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d AppKit alpha=%g expected=%g",phase,w.alphaValue,expectedAlpha);
            if (!w.contentView || w.contentView.hidden!=wantHidden)
                return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d drawable view exists=%d hidden=%d expected hidden=%d",
                    phase,w.contentView!=nil,w.contentView.hidden,wantHidden);
            NSNumber *actualDisplay=screen.deviceDescription[@"NSScreenNumber"];
            if (orderedOut || appHidden) {
                // An actually ordered-out NSWindow can have no current screen.
                // Use the explicitly pinned display, never another monitor.
                // If AppKit reports a different current screen, still fail.
                if (w.isMiniaturized)
                    return rejectWindow(w,state,VE_GATE_UNSAFE,
                        "phase=%d ordered out while app hidden=%d minimized=%d; no automatic recovery",
                        phase,NSApp.isHidden,w.isMiniaturized);
                if (actualDisplay && ![actualDisplay isEqualToNumber:wanted])
                    return rejectWindow(w,state,VE_GATE_UNSAFE,
                        "phase=%d ordered-out window changed display (actual=%u expected=%u)",
                        phase,actualDisplay.unsignedIntValue,wanted.unsignedIntValue);
                screen=screenWithID(wanted.unsignedIntValue);
                if (!screen)
                    return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d ordered-out display %u no longer active",
                        phase,wanted.unsignedIntValue);
            } else if (!screen || ![actualDisplay isEqualToNumber:wanted])
                return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d selected display changed (actual=%u expected=%u, screen=%d)",
                    phase,actualDisplay.unsignedIntValue,wanted.unsignedIntValue,screen!=nil);
            const NSRect expectedFrame=state->gate.full_frame ? screen.frame : stagingFrame(screen.frame);
            if (!closeFrame(w.frame,expectedFrame))
                return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d AppKit frame=(%g,%g %gx%g) expected=(%g,%g %gx%g) full=%d",
                    phase,w.frame.origin.x,w.frame.origin.y,w.frame.size.width,w.frame.size.height,
                    expectedFrame.origin.x,expectedFrame.origin.y,expectedFrame.size.width,expectedFrame.size.height,
                    state->gate.full_frame);
            const double now = NSProcessInfo.processInfo.systemUptime;
            NSNumber *next = objc_getAssociatedObject(w, &veNextRegistryCheckKey);
            if (orderedOut || appHidden || now >= next.doubleValue) {
                if (!noWallpaperFocus())
                    return rejectWindow(w,state,VE_GATE_UNSAFE,
                        "phase=%d wallpaper became active in LaunchServices (app=%d running-app=%d front-self=%d key=%d)",
                        phase,NSApp.isActive,NSRunningApplication.currentApplication.isActive,
                        NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier==getpid(),w.isKeyWindow);
                if (NSApp.activationPolicy!=NSApplicationActivationPolicyAccessory)
                    return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d activation policy changed (%ld)",phase,(long)NSApp.activationPolicy);
                if (ve_mac_session()!=0)
                    return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d no logged-in local WindowServer session",phase);
                if (!screenWithID(wanted.unsignedIntValue))
                    return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d selected display %u is no longer online/active",phase,wanted.unsignedIntValue);
                if (!safeWindow(w,screen,state->gate.full_frame))
                    return rejectWindow(w,state,VE_GATE_UNSAFE,
                        "phase=%d desktop policy invalid (collection=0x%lx style=0x%lx layer=%ld)",
                        phase,(unsigned long)w.collectionBehavior,(unsigned long)w.styleMask,(long)w.level);
                objc_setAssociatedObject(w, &veNextRegistryCheckKey, @(now + 1), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
            }
            if (appHidden) {
                // This is the application-wide startup state (not ordinary
                // window ordering). Clear it once without activating, only
                // when every own wallpaper window is still safe tiny staging.
                // No GPU/input/opacity progress while it remains hidden.
                if (!requestInitialUnhide(allStartupWindowsSafe(now),now,YES) ||
                    !allStartupWindowsSafe(now)) {
                    return rejectWindow(w,state,VE_GATE_UNSAFE,
                        "phase=%d app hidden=1; initial nonactivating unhide unavailable (allowed=%d used=%d completed=%d)",
                        phase,veStartup.permitted,veStartup.requested,veStartup.completed);
                }
                return YES;
            }
            ve_startup_observe_unhidden(&veStartup);
            if (!state->orderAttempted) {
                // show() intentionally left a never-ordered tiny window while
                // the one startup unhide was pending. It has no trustworthy
                // server layer yet; do the FIRST order, not an ordered-out
                // recovery or a query of its default WindowServer record.
                if (phase!=VE_GATE_HIDDEN || state->gate.full_frame ||
                    !safeWindow(w,screen,NO) || w.alphaValue!=0 || !w.contentView.hidden ||
                    !noWallpaperFocus() || !ve_gate_order_transition(&state->gate,now))
                    return rejectWindow(w,state,VE_GATE_UNSAFE,"deferred first order is no longer safe");
                [w orderFrontRegardless];
                state->orderAttempted=YES;
                NSNumber *newDisplay=w.screen.deviceDescription[@"NSScreenNumber"];
                if (!safeWindow(w,screen,NO) || w.alphaValue!=0 || !w.contentView.hidden ||
                    !noWallpaperFocus() || (newDisplay && ![newDisplay isEqualToNumber:wanted]))
                    return rejectWindow(w,state,VE_GATE_UNSAFE,"deferred first order violated transparent desktop policy");
                state->nextProbe=state->gate.not_before;
                fprintf(stderr,"macOS desktop: startup unhidden; first tiny order submitted without activation.\n");
                return YES;
            }
            if (phase==VE_GATE_HIDDEN && orderedOut!=state->lastOrderedOut) {
                if (!ve_gate_order_transition(&state->gate,now))
                    return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d transparent staging ordering changed after original deadline (retries=%u)",
                        phase,state->gate.order_retries);
                state->lastOrderedOut=orderedOut;
                state->nextProbe=fmax(state->nextProbe,state->gate.not_before);
            }
            if (orderedOut) {
                // Safe native staging only. Do not query before a genuine
                // event-loop/WindowServer transaction interval has elapsed.
                if (now>=state->gate.deadline)
                    return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d transparent staging stayed ordered out until deadline (retries=%u)",
                        phase,state->gate.order_retries);
                if (now<state->nextProbe || !ve_gate_probe_due(&state->gate,now)) return YES;
                VEServerEvidence e=ve_server_evidence(w,level.integerValue);
                const int recovery=ve_gate_order_out(&state->gate,e.obs,now);
                if (recovery==VE_ORDER_FAIL)
                    return rejectWindow(w,state,VE_GATE_UNSAFE,
                        "phase=%d ordered-out stage cannot safely retry (retries=%u layer=%ld known=%d expected=%ld alpha=%g known=%d): %s",
                        phase,state->gate.order_retries,(long)e.layer,(int)e.obs.have_layer,
                        (long)level.integerValue,e.obs.alpha,(int)e.obs.have_alpha,e.reason);
                if (recovery==VE_ORDER_WAIT) return YES;
                // A missing server record for an offscreen window is not a
                // pass; it permits only the same safe 1-point, contentless
                // alpha-zero staging operation as initial order. Restart all
                // independent evidence. Never re-order a full-size drawable.
                [w setFrame:stagingFrame(screen.frame) display:NO];
                if (!safeWindow(w,screen,NO) || w.alphaValue!=0 || !w.contentView.hidden ||
                    w.isKeyWindow || NSApp.isActive)
                    return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d ordered-out retry could not stage a safe tiny hidden window",phase);
                [w orderFrontRegardless];
                NSNumber *restagedDisplay=w.screen.deviceDescription[@"NSScreenNumber"];
                if (!safeWindow(w,screen,NO) || w.alphaValue!=0 || !w.contentView.hidden ||
                    w.isKeyWindow || NSApp.isActive ||
                    (restagedDisplay && ![restagedDisplay isEqualToNumber:wanted]))
                    return rejectWindow(w,state,VE_GATE_UNSAFE,"phase=%d ordered-out retry violated transparent desktop policy",phase);
                state->nextProbe=state->gate.not_before;
                fprintf(stderr,"macOS desktop: transparent stage ordered out; tiny hidden retry %u/2, full proof reset.\n",
                    state->gate.order_retries);
                return YES;
            }
            return advanceReveal(w,state,now) ? 1 : 0;
        } @catch (NSException *exception) {
            return rejectWindow(w,state,VE_GATE_UNSAFE,"AppKit exception in health check: %s",
                exception.name.UTF8String ?: "unknown");
        }
    }
}

// Copy a bounded error into caller-owned storage. Never return an ObjC-owned
// string or a pointer to a temporary autoreleasepool.
void ve_mac_failure_text(void *handle, char *out, size_t capacity) {
    if (!out || !capacity) return;
    snprintf(out,capacity,"%s","native attachment guard failed without a staged window");
    if (![NSThread isMainThread]) return;
    @autoreleasepool {
        @try {
            NSWindow *w=((__bridge NSView *)handle).window;
            VEWindowReveal *state=w ? objc_getAssociatedObject(w,&veRevealKey) : nil;
            if (state && state->failure[0])
                snprintf(out,capacity,"%s",state->failure);
        } @catch (NSException *exception) { (void)exception; }
    }
}

void ve_mac_stop_wallpaper(void *handle) {
    if (![NSThread isMainThread]) return;
    @autoreleasepool {
        @try {
            NSWindow *w=((__bridge NSView *)handle).window;
            // Only our own attached wallpaper windows, never settings,
            // Finder or another application's window.
            if (!w || !objc_getAssociatedObject(w,&veDisplayKey)) return;
            w.contentView.hidden=YES;
            w.alphaValue=0;
            [w orderOut:nil];
        } @catch (NSException *exception) {
            fprintf(stderr,"macOS wallpaper lease: native order-out exception: %s\n",
                exception.name.UTF8String ?: "unknown");
        }
    }
}

#if defined(__x86_64__)
// Intentional withdrawal during an Intel Metal lease drain. The old visible
// proof has ended: do not call the opaque-layer gate on this withdrawn window.
// Check only the owned attached NSWindow; a retained WindowServer record
// must not report it onscreen and nontransparent. Keep all resources until
// the independent GPU fence retires. Never order or activate anything here.
int ve_mac_wallpaper_withdrawn(void *handle) {
    if (![NSThread isMainThread]) return 0;
    @autoreleasepool {
        @try {
            NSWindow *w=((__bridge NSView *)handle).window;
            NSNumber *display=w ? objc_getAssociatedObject(w,&veDisplayKey) : nil;
            NSNumber *level=w ? objc_getAssociatedObject(w,&veLevelKey) : nil;
            if (!w || !display || !level || !w.contentView || !w.contentView.hidden ||
                w.isVisible || w.alphaValue!=0 || w.isKeyWindow ||
                !w.ignoresMouseEvents || !noWallpaperFocus()) return 0;
            VEServerEvidence e=ve_server_evidence(w,level.integerValue);
            if (e.onscreen && (!e.obs.have_alpha || e.obs.alpha!=0)) return 0;
            // A gone/offscreen WindowServer record is expected after an
            // intentional order-out; local hidden/alpha-zero evidence and
            // prior committed native proof are still mandatory.
            return 1;
        } @catch (NSException *exception) {
            (void)exception;
            return 0;
        }
    }
}
#endif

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
                rejectWindow(w,state,VE_GATE_UNSAFE,
                    "input poll guard: display=%u expected=%u screen=%d click-through=%d key=%d",
                    [screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue],
                    wanted.unsignedIntValue,screen!=nil,w.ignoresMouseEvents,w.isKeyWindow);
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
            if ([front.bundleIdentifier isEqualToString:veSettingsBundle]) return;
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
