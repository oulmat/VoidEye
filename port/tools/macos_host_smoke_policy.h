#ifndef VOIDEYE_MACOS_HOST_SMOKE_POLICY_H
#define VOIDEYE_MACOS_HOST_SMOKE_POLICY_H

// Test-fixture policy only. Unknown observations can never establish PASS.
// A witnessed unsafe level, key window, or activation is sticky failure.
#include <stdbool.h>
#include <stdint.h>

typedef enum {
    VE_LEVEL_MISSING = 0,
    VE_LEVEL_MATCH = 1,
    VE_LEVEL_MISMATCH = 2,
} VELevelEvidence;

typedef struct {
    int32_t own, baseline;
    bool unsafe;
    bool foreground_uncertain;
    unsigned match_streak;
} VEHostEvidence;

static inline VEHostEvidence ve_host_begin(int32_t own, int32_t baseline) {
    return (VEHostEvidence){
        .own = own,
        .baseline = baseline,
        .foreground_uncertain = baseline <= 0 || baseline == own,
    };
}

// A different foreground process is not proof of our test stealing focus:
// it may reflect an outside actor. Require a stable, known, non-self baseline.
static inline void ve_host_focus(VEHostEvidence *e, int32_t foreground, bool active, bool key) {
    if (active || key || foreground == e->own) e->unsafe = true;
    if (foreground <= 0 || foreground != e->baseline) e->foreground_uncertain = true;
}
static inline void ve_host_layer(VEHostEvidence *e, VELevelEvidence level) {
    if (level == VE_LEVEL_MISMATCH) e->unsafe = true;
    if (level == VE_LEVEL_MATCH) {
        if (e->match_streak < 2) ++e->match_streak;
    } else {
        e->match_streak = 0;
    }
}
// The caller must additionally prove native safety/withdrawal and log reasons.
static inline int ve_host_exit(const VEHostEvidence *e) {
    if (e->unsafe) return 1;
    return e->foreground_uncertain || e->match_streak < 2 ? 77 : 0;
}
#endif
