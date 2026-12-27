#ifndef VOIDEYE_MACOS_REVEAL_GATE_H
#define VOIDEYE_MACOS_REVEAL_GATE_H
#include <stdbool.h>

// A hidden mismatch may be a pending WindowServer transaction. It can only
// be retried while the window has zero alpha. Visible mismatches are terminal.
enum {
    VE_GATE_HIDDEN=1, VE_GATE_REVEALING=2, VE_GATE_VERIFIED=3,
    VE_GATE_UNSAFE=-1, VE_GATE_BLOCKED=-2
};
typedef struct {
    int phase;
    double deadline;
    unsigned hidden_matches;
    bool seen_hidden_mismatch;
} VERevealGate;
typedef struct {
    bool have_layer, have_alpha, layer_matches;
    double alpha;
} VERevealObservation;
static inline VERevealGate ve_gate_begin(double now) {
    return (VERevealGate){.phase=VE_GATE_HIDDEN,.deadline=now+3.0};
}
static inline int ve_gate_step(VERevealGate *g, VERevealObservation o, double now) {
    if (g->phase < 0) return g->phase;
    if (g->phase == VE_GATE_HIDDEN) {
        if (o.have_alpha && o.alpha != 0.0) return g->phase=VE_GATE_UNSAFE;
        if (o.have_layer && !o.layer_matches) g->seen_hidden_mismatch=true;
        if (now >= g->deadline)
            return g->phase=g->seen_hidden_mismatch ? VE_GATE_UNSAFE : VE_GATE_BLOCKED;
        if (o.have_alpha && o.have_layer && o.layer_matches) {
            if (++g->hidden_matches >= 2) {
                g->deadline=now+1.0;
                return g->phase=VE_GATE_REVEALING;
            }
        } else {
            g->hidden_matches=0;
        }
        return g->phase;
    }
    // There is no evidence-free visible grace period. Retaining an independently
    // confirmed safe layer while a known zero alpha becomes one is acceptable.
    if (o.have_layer && !o.layer_matches) return g->phase=VE_GATE_UNSAFE;
    if (!o.have_layer || !o.have_alpha) return g->phase=VE_GATE_BLOCKED;
    if (g->phase == VE_GATE_REVEALING) {
        if (now >= g->deadline) return g->phase=VE_GATE_BLOCKED;
        if (o.alpha == 1.0) return g->phase=VE_GATE_VERIFIED;
        return g->phase;
    }
    if (o.alpha != 1.0) return g->phase=VE_GATE_UNSAFE;
    return g->phase;
}
#endif
