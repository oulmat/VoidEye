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
    double not_before;
    unsigned hidden_matches;
    bool seen_hidden_mismatch;
    bool full_frame;
} VERevealGate;
typedef struct {
    bool have_layer, have_alpha, layer_matches;
    double alpha;
} VERevealObservation;
static inline VERevealGate ve_gate_begin(double now) {
    return (VERevealGate){.phase=VE_GATE_HIDDEN,.deadline=now+3.0,.not_before=now+.2};
}
static inline bool ve_gate_probe_due(const VERevealGate *g,double now) {
    return now>=g->not_before;
}
static inline int ve_gate_step(VERevealGate *g, VERevealObservation o, double now) {
    if (g->phase < 0) return g->phase;
    // Even an accidentally supplied out-of-order opaque observation fails
    // closed; do not treat it as transparency evidence during the delay.
    if (g->phase==VE_GATE_HIDDEN && o.have_alpha && o.alpha!=0)
        return g->phase=VE_GATE_UNSAFE;
    // The caller MUST defer the actual query; an early/default record is
    // not verified evidence. No content may be visible during this wait.
    if (!ve_gate_probe_due(g,now)) return g->phase;
    if (g->phase == VE_GATE_HIDDEN) {
        if (o.have_layer && !o.layer_matches) g->seen_hidden_mismatch=true;
        if (now >= g->deadline)
            return g->phase=g->seen_hidden_mismatch ? VE_GATE_UNSAFE : VE_GATE_BLOCKED;
        if (o.have_alpha && o.have_layer && o.layer_matches) {
            if (++g->hidden_matches >= 2) {
                if (!g->full_frame) {
                    // Proven only for tiny, content-hidden staging window.
                    // Expansion changes the native window; prove again.
                    g->full_frame=true;
                    g->hidden_matches=0;
                    g->not_before=now+.2;
                    return g->phase;
                }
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
