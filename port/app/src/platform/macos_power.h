#ifndef VOIDEYE_MACOS_POWER_H
#define VOIDEYE_MACOS_POWER_H
#include <stdint.h>

// Ordinary render-scheduling hints only. These flags never relax attachment proof.
enum {
    VE_MAC_SESSION_INACTIVE = 1u << 0,
    VE_MAC_LOGIN_WINDOW = 1u << 1,
    VE_MAC_SYSTEM_SLEEP = 1u << 2,
    VE_MAC_ON_BATTERY = 1u << 3,
    VE_MAC_LOW_POWER = 1u << 4,

    VE_MAC_DISPLAY_ASLEEP = 1u << 0,
    VE_MAC_WINDOW_COVERED = 1u << 1,
};
int ve_mac_power_begin(void);
uint32_t ve_mac_power_observed(void);
uint32_t ve_mac_power_snapshot(void);
uint32_t ve_mac_power_output(void *handle);
#ifdef VOIDEYE_MAC_POWER_TEST
int ve_mac_power_test_begin(void *center);
void ve_mac_power_test_end(void *center);
#endif
#endif
