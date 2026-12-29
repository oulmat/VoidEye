// Standalone GUI host check for an isolated, logged-in test Mac.
// Queries only its own candidate window ID; no pixels, global input events or
// other-window lists. Failures are distinguished from unavailable evidence.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#include <stdint.h>
#include <stdio.h>
#include <unistd.h>
#include "macos_host_smoke_policy.h"
#include "../app/src/platform/macos_server_evidence.h"

extern int ve_mac_session(void);
extern int ve_mac_attach(void *view, uint32_t display);
extern int ve_mac_show(void *view);
extern int ve_mac_healthy(void *view);
extern int ve_mac_reveal_state(void *view);

static pid_t frontPID(void) {
    NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
    if (!front || front.isTerminated || [front.bundleIdentifier isEqualToString:@"com.apple.loginwindow"])
        return 0;
    return front.processIdentifier;
}

// kCGWindowListOptionIncludingWindow alone is NOT a valid way to identify a
// single window. Apple's documentation also distinguishes AppKit's local
// window number from a WindowServer ID. Query a candidate ID, then require
// both exact identity and owner PID. Never fall back to another window or
// desktop-wide enumeration. Missing/unmatched metadata is inconclusive.
static VELevelEvidence ownLevel(NSWindow *w, pid_t pid, NSInteger *observed, const char **reason) {
    if (pid!=getpid()) {*reason="invalid test owner";return VE_LEVEL_MISSING;}
    VEServerEvidence actual=ve_server_evidence(w,w.level);
    *reason=actual.reason;
    if (!actual.obs.have_layer) return VE_LEVEL_MISSING;
    *observed=actual.layer;
    if (!actual.obs.layer_matches ||
        actual.layer<=CGWindowLevelForKey(kCGDesktopWindowLevelKey) ||
        actual.layer>=CGWindowLevelForKey(kCGDesktopIconWindowLevelKey)) {
        *reason="own WindowServer layer differs from required desktop level";
        return VE_LEVEL_MISMATCH;
    }
    if (!actual.obs.have_alpha || actual.obs.alpha!=1 || !actual.onscreen) {
        *reason="correct layer without confirmed opaque, onscreen commit";
        return VE_LEVEL_MISSING;
    }
    *reason="exact own WindowServer ID, PID, layer, alpha and onscreen";
    return VE_LEVEL_MATCH;
}

static int gateResult(void *view, const char *phase) {
    int state=ve_mac_reveal_state(view);
    fprintf(stderr,"%s: native desktop handshake failed during %s (phase=%d).\n",
        state==VE_GATE_BLOCKED ? "BLOCKED" : "FAIL",phase,state);
    return state==VE_GATE_BLOCKED ? 77 : 1;
}

static void pump(void) {
    // Let AppKit/WindowServer commit order and activation notifications.
    // This is a fixed slice; no unbounded wait, sleeps alone or nested app.run.
    const double end = NSProcessInfo.processInfo.systemUptime + 0.05;
    CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, false);
    const double remaining = end - NSProcessInfo.processInfo.systemUptime;
    if (remaining > 0) [NSThread sleepForTimeInterval:remaining];
}

static void sampleFocus(VEHostEvidence *e, NSApplication *app, NSWindow *w,
                        BOOL notifiedActive, BOOL notifiedKey, const char *phase) {
    const pid_t front = frontPID();
    const BOOL active = app.isActive || notifiedActive;
    const BOOL key = w.isKeyWindow || notifiedKey;
    ve_host_focus(e, front, active, key);
    fprintf(stdout, "focus[%s] baseline=%d foreground=%d own=%d active=%d key=%d\n",
            phase, (int)e->baseline, (int)front, (int)e->own, (int)active, (int)key);
}

int main(void) {
    @autoreleasepool {
        if (ve_mac_session() != 0) {
            fprintf(stderr, "BLOCKED: not a logged-in local WindowServer session.\n");
            return 77;
        }
        const pid_t own = getpid();
        const pid_t baseline = frontPID(); // before NSApplication initialization
        fprintf(stdout, "foreground before launch: %d (own PID: %d)\n", (int)baseline, (int)own);
        if (baseline == own) {
            fprintf(stderr, "BLOCKED: test already owns foreground before initialization; need independent non-test foreground.\n");
            return 77;
        }
        VEHostEvidence evidence = ve_host_begin(own, baseline);
        NSApplication *app = NSApplication.sharedApplication;
        __block BOOL activated = NO, becameKey = NO;
        NSNotificationCenter *nc = NSNotificationCenter.defaultCenter;
        id activeObserver = [nc addObserverForName:NSApplicationDidBecomeActiveNotification
            object:app queue:nil usingBlock:^(NSNotification *note) { (void)note; activated = YES; }];
        id keyObserver = nil;
        NSWindow *w = nil;
        @try {
            sampleFocus(&evidence, app, nil, activated, becameKey, "app-created");
            if (evidence.unsafe) {
                fprintf(stderr, "FAIL: startup activated the test process.\n");
                return 1;
            }
            if (![app setActivationPolicy:NSApplicationActivationPolicyAccessory]) {
                fprintf(stderr, "FAIL: cannot select accessory policy.\n");
                return 1;
            }
            [app finishLaunching];
            pump();
            sampleFocus(&evidence, app, nil, activated, becameKey, "app-launched");
            if (evidence.unsafe) {
                fprintf(stderr, "FAIL: accessory startup activated the test process.\n");
                return 1;
            }
            NSScreen *screen = NSScreen.mainScreen;
            if (!screen) { fprintf(stderr, "BLOCKED: no NSScreen.\n"); return 77; }
            w = [[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,80,40)
                styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
            if (!w || !w.contentView) {
                fprintf(stderr, "FAIL: could not create test NSWindow and view.\n");
                return 1;
            }
            keyObserver = [nc addObserverForName:NSWindowDidBecomeKeyNotification object:w
                queue:nil usingBlock:^(NSNotification *note) { (void)note; becameKey = YES; }];
            void *view = (__bridge void *)w.contentView;
            const uint32_t display = [screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
            int rc = ve_mac_attach(view, display);
            if (rc != 0 || w.isVisible || w.isKeyWindow || w.alphaValue!=0 ||
                !w.contentView.hidden || w.frame.size.width!=1 || w.frame.size.height!=1) {
                fprintf(stderr, "FAIL: attach must configure hidden (%d).\n", rc); return 1;
            }
            sampleFocus(&evidence, app, w, activated, becameKey, "before-reveal");
            if (evidence.unsafe) {
                fprintf(stderr, "FAIL: hidden attachment activated or keyed the test.\n");
                return 1;
            }
            const NSInteger desktop = CGWindowLevelForKey(kCGDesktopWindowLevelKey);
            const NSInteger icons = CGWindowLevelForKey(kCGDesktopIconWindowLevelKey);
            fprintf(stdout, "levels: desktop=%ld expected=%ld icons=%ld display=%u\n",
                (long)desktop, (long)w.level, (long)icons, display);
            rc = ve_mac_show(view);
            if (rc != 0) return gateResult(view,"transparent staging");
            // Same asynchronous handshake as the Rust event loop. This is
            // a standalone executable, so it may pump bounded AppKit slices.
            const double gateDeadline=NSProcessInfo.processInfo.systemUptime+4.5;
            while (ve_mac_reveal_state(view)!=VE_GATE_VERIFIED) {
                sampleFocus(&evidence,app,w,activated,becameKey,"transparent-stage");
                if (evidence.unsafe) {
                    fprintf(stderr,"FAIL: test activated or keyed during staging.\n"); return 1;
                }
                if (!ve_mac_healthy(view)) return gateResult(view,"staging/commit");
                if (NSProcessInfo.processInfo.systemUptime>=gateDeadline) {
                    fprintf(stderr,"FAIL: bounded desktop verification did not terminate.\n"); return 1;
                }
                pump();
            }
            if (!w.isVisible || !w.ignoresMouseEvents || w.isKeyWindow || w.alphaValue!=1 ||
                !ve_mac_healthy(view)) {
                return gateResult(view,"verified reveal");
            }
            // Sample immediately AND pump through a bounded observation
            // period: accept delayed evidence, never a witnessed mismatch or
            // activation. Require two final confirmed snapshots.
            const char *reason = "not sampled";
            const double deadline = NSProcessInfo.processInfo.systemUptime + 1.0;
            for (unsigned i = 0; i <= 20; ++i) {
                @autoreleasepool {
                    sampleFocus(&evidence, app, w, activated, becameKey, "visible");
                    if (evidence.unsafe) {
                        fprintf(stderr, "FAIL: test became active, key or foreground.\n"); return 1;
                    }
                    if (!ve_mac_healthy(view) || !w.isVisible || !w.ignoresMouseEvents) {
                        return gateResult(view,"visible");
                    }
                    NSInteger observed = 0;
                    VELevelEvidence level = ownLevel(w, own, &observed, &reason);
                    if (level != VE_LEVEL_MISSING)
                        fprintf(stdout, "layer attempt=%u observed=%ld expected=%ld (%s)\n",
                            i+1, (long)observed, (long)w.level, reason);
                    else
                        fprintf(stdout, "layer attempt=%u inconclusive: %s\n", i+1, reason);
                    ve_host_layer(&evidence, level);
                    if (evidence.unsafe) {
                        fprintf(stderr, "FAIL: observed incorrect own WindowServer layer.\n"); return 1;
                    }
                }
                if (i == 20 || NSProcessInfo.processInfo.systemUptime >= deadline) break;
                pump();
            }

            // Even if independent evidence was unavailable, exercise the
            // guard. Wrong but lower level; affects only this fixture window.
            w.level = desktop;
            if (ve_mac_healthy(view) || w.isVisible) {
                fprintf(stderr, "FAIL: mismatch didn't withdraw the window.\n"); return 1;
            }
            pump();
            sampleFocus(&evidence, app, w, activated, becameKey, "withdrawn");
            int result = ve_host_exit(&evidence);
            if (result == 1) {
                fprintf(stderr, "FAIL: activation/key transition during withdrawal.\n");
            } else if (result == 77) {
                fprintf(stderr, "BLOCKED: native guards passed, but independent desktop evidence incomplete. foreground=%s, layer=%s (stable matches=%u).\n",
                    evidence.foreground_uncertain ? "missing/changed baseline" : "stable external baseline",
                    reason, evidence.match_streak);
            } else {
                fprintf(stdout, "PASS: native hidden attach / stable external foreground / non-key show / own WindowServer layer / fail-closed withdrawal. Screen %u.\n", display);
            }
            return result;
        } @finally {
            [w orderOut:nil];
            if (keyObserver) [nc removeObserver:keyObserver];
            [nc removeObserver:activeObserver];
        }
    }
}
