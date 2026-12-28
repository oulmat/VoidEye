// Read-only scheduling hints. No foreign window lists, pixels, input events,
// display capture, private lock keys, permission requests or activation.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <IOKit/ps/IOPowerSources.h>
#import <IOKit/ps/IOPSKeys.h>
#include <stdatomic.h>
#include "macos_power.h"

static atomic_uint veObserved;
static NSArray *veObservers;

uint32_t ve_mac_power_observed(void) {
    return atomic_load_explicit(&veObserved, memory_order_relaxed);
}

static int beginWithCenter(NSNotificationCenter *center) {
    if (![NSThread isMainThread] || !center) return 0;
    @autoreleasepool {
        if (veObservers) return 1;
        NSMutableArray *tokens = [NSMutableArray new];
        @try {
            // queue:nil: handlers only update atomics, no AppKit calls or GPU work.
            const uint32_t bits[] = {
                VE_MAC_SESSION_INACTIVE, VE_MAC_SESSION_INACTIVE,
                VE_MAC_SYSTEM_SLEEP, VE_MAC_SYSTEM_SLEEP
            };
            NSArray<NSNotificationName> *names = @[
                NSWorkspaceSessionDidResignActiveNotification,
                NSWorkspaceSessionDidBecomeActiveNotification,
                NSWorkspaceWillSleepNotification,
                NSWorkspaceDidWakeNotification,
            ];
            for (NSUInteger i = 0; i < names.count; ++i) {
                const uint32_t bit = bits[i];
                const BOOL set = (i % 2 == 0);
                id token = [center addObserverForName:names[i]
                                              object:nil
                                               queue:nil
                                          usingBlock:^(NSNotification *notification) {
                    (void)notification;
                    if (set) atomic_fetch_or_explicit(&veObserved, bit, memory_order_relaxed);
                    else atomic_fetch_and_explicit(&veObserved, ~bit, memory_order_relaxed);
                }];
                if (!token) {
                    for (id old in tokens) [center removeObserver:old];
                    atomic_store_explicit(&veObserved, 0, memory_order_relaxed);
                    return 0;
                }
                [tokens addObject:token];
            }
            // One wallpaper process / event loop. Idempotent across output rebuilds.
            veObservers = [tokens copy];
            return 1;
        } @catch (NSException *exception) {
            (void)exception;
            for (id token in tokens) [center removeObserver:token];
            atomic_store_explicit(&veObserved, 0, memory_order_relaxed);
            return 0;
        }
    }
}

int ve_mac_power_begin(void) {
    if (![NSThread isMainThread]) return 0;
    @autoreleasepool {
        @try {
            return beginWithCenter(NSWorkspace.sharedWorkspace.notificationCenter);
        } @catch (NSException *exception) {
            (void)exception;
            return 0;
        }
    }
}

#ifdef VOIDEYE_MAC_POWER_TEST
// Test-only adapter to an isolated local notification center. The real
// workspace center never receives synthetic session/OS events from the test.
int ve_mac_power_test_begin(void *handle) {
    return beginWithCenter((__bridge NSNotificationCenter *)handle);
}
void ve_mac_power_test_end(void *handle) {
    NSNotificationCenter *center = (__bridge NSNotificationCenter *)handle;
    for (id token in veObservers) [center removeObserver:token];
    veObservers = nil;
    atomic_store_explicit(&veObserved, 0, memory_order_relaxed);
}
#endif

uint32_t ve_mac_power_snapshot(void) {
    uint32_t bits = ve_mac_power_observed();
    if (![NSThread isMainThread]) return bits;
    @autoreleasepool {
      @try {
        // Only documented CGSession keys. Unknown session state is not a
        // live-session proof: the native host guard remains independent.
        CFDictionaryRef session = CGSessionCopyCurrentDictionary();
        if (session) {
            if (CFDictionaryGetValue(session, kCGSessionOnConsoleKey) != kCFBooleanTrue ||
                CFDictionaryGetValue(session, kCGSessionLoginDoneKey) != kCFBooleanTrue)
                bits |= VE_MAC_SESSION_INACTIVE;
            CFRelease(session);
        }
        // Loginwindow is a useful affirmative hint, not a universal lock API.
        if ([NSWorkspace.sharedWorkspace.frontmostApplication.bundleIdentifier
                isEqualToString:@"com.apple.loginwindow"])
            bits |= VE_MAC_LOGIN_WINDOW;
        CFTypeRef info = IOPSCopyPowerSourcesInfo();
        if (info) {
            CFStringRef source = IOPSGetProvidingPowerSourceType(info);
            if (source && CFEqual(source, CFSTR(kIOPSBatteryPowerValue)))
                bits |= VE_MAC_ON_BATTERY;
            CFRelease(info);
        }
        if (@available(macOS 12.0, *)) {
            if ([NSProcessInfo.processInfo isLowPowerModeEnabled])
                bits |= VE_MAC_LOW_POWER;
        }
      } @catch (NSException *exception) {
          (void)exception;
          // Keep the known observations; never let an Objective-C exception
          // unwind into Rust or act as permission to alter attachment.
      }
    }
    return bits;
}

uint32_t ve_mac_power_output(void *handle) {
    if (!handle || ![NSThread isMainThread]) return 0;
    @autoreleasepool {
        @try {
            // Only our own winit NSView/NSWindow, kept alive by Rust for
            // this synchronous read. No window enumeration or reordering.
            NSWindow *window = ((__bridge NSView *)handle).window;
            if (!window) return 0;
            uint32_t bits = 0;
            NSNumber *display = window.screen.deviceDescription[@"NSScreenNumber"];
            if (display && CGDisplayIsAsleep(display.unsignedIntValue))
                bits |= VE_MAC_DISPLAY_ASLEEP;
            if (!(window.occlusionState & NSWindowOcclusionStateVisible))
                bits |= VE_MAC_WINDOW_COVERED;
            return bits;
        } @catch (NSException *exception) {
            (void)exception;
            return 0;
        }
    }
}
