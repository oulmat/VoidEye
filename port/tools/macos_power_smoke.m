// Isolated native API/observer smoke, not a physical lock or display sleep.
// Post only to this process's ordinary NSNotificationCenter, never the system.
#import <AppKit/AppKit.h>
#include <stdio.h>
#include <unistd.h>
#include "../app/src/platform/macos_power.h"

static int insist(int ok, const char *why) {
    if (!ok) fprintf(stderr, "FAIL: %s\n", why);
    return ok;
}

int main(void) {
    @autoreleasepool {
        NSWorkspace *workspace = NSWorkspace.sharedWorkspace;
        NSNotificationCenter *center = [NSNotificationCenter new];
        void *testCenter = (__bridge void *)center;
        if (!insist(ve_mac_power_test_begin(testCenter), "could not register isolated test observers") ||
            !insist(ve_mac_power_test_begin(testCenter), "registration must be idempotent")) return 1;
        if (!insist(workspace.frontmostApplication.processIdentifier != getpid(),
                    "test unexpectedly became frontmost")) return 1;
        [center postNotificationName:NSWorkspaceSessionDidResignActiveNotification object:workspace];
        [center postNotificationName:NSWorkspaceWillSleepNotification object:workspace];
        uint32_t mask = VE_MAC_SESSION_INACTIVE | VE_MAC_SYSTEM_SLEEP;
        if (!insist((ve_mac_power_observed() & mask) == mask, "both observer hints must stick") ||
            !insist((ve_mac_power_snapshot() & mask) == mask, "snapshot loses observer hints")) return 1;
        [center postNotificationName:NSWorkspaceSessionDidBecomeActiveNotification object:workspace];
        if (!insist((ve_mac_power_observed() & mask) == VE_MAC_SYSTEM_SLEEP,
                    "session restore must not clear independent sleep hint")) return 1;
        [center postNotificationName:NSWorkspaceDidWakeNotification object:workspace];
        if (!insist((ve_mac_power_observed() & mask) == 0, "wake did not clear observed sleep") ||
            !insist(ve_mac_power_output(NULL) == 0, "missing own view must give no hints") ||
            !insist(workspace.frontmostApplication.processIdentifier != getpid(),
                    "power probing stole foreground")) return 1;
        // No synthetic notifications are posted to the workspace center.
        ve_mac_power_test_end(testCenter);
        if (!insist(ve_mac_power_begin(), "could not register real workspace observers") ||
            !insist(ve_mac_power_begin(), "real registration must be idempotent")) return 1;
        // IOKit power source and current public session state are queried,
        // but CI is not a physical notebook and no specific value is assumed.
        printf("PASS: native power observations and independent clears; actual snapshot=0x%08x; no activation.\n",
               ve_mac_power_snapshot());
        return 0;
    }
}
