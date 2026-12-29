#ifndef VOIDEYE_MACOS_REVEAL_GATE_H
#define VOIDEYE_MACOS_REVEAL_GATE_H
#include <stdbool.h>

// A hidden mismatch may be a pending WindowServer transaction. It can only
// be retried while the window has zero alpha. Visible mismatches are terminal.
enum {
    VE_GATE_HIDDEN=1, VE_GATE_REVEALING=2, VE_GATE_VERIFIED=3,
    VE_GATE_UNSAFE=-1, VE_GATE_BLOCKED=-2
};
// App-wide hidden state can be a launch artifact of a background-only agent.
// Exactly one initial nonactivating unhide permission per child. A later
// create, successful unhide followed by another hide, unsafe window or any
// opacity commit must permanently disarm it.
typedef struct {
    bool initialized, permitted, requested, completed;
    double deadline;
} VEStartupVisibility;
enum { VE_UNHIDE_REFUSE=-1, VE_UNHIDE_WAIT=0, VE_UNHIDE_REQUEST=1 };
static inline void ve_startup_prepare(VEStartupVisibility *s,bool nonactivating_startup) {
    if (s->initialized) {s->permitted=false;return;}
    s->initialized=true;
    s->permitted=nonactivating_startup;
}
static inline void ve_startup_disarm(VEStartupVisibility *s) {s->permitted=false;}
static inline void ve_startup_observe_unhidden(VEStartupVisibility *s) {
    if (s->requested) {s->completed=true;s->permitted=false;}
}
static inline int ve_startup_hidden(VEStartupVisibility *s,bool safe,double now,bool event_loop_tick) {
    if (!safe || !s->permitted || s->completed) {
        s->permitted=false;
        return VE_UNHIDE_REFUSE;
    }
    if (!s->requested) {
        s->requested=true;
        // Creation may block in GPU initialization. Start the pending
        // acknowledgement timeout on the actual event loop, not that delay.
        s->deadline=event_loop_tick ? now+.6 : 0;
        return VE_UNHIDE_REQUEST;
    }
    if (s->deadline==0) {
        if (event_loop_tick) s->deadline=now+.6;
        return VE_UNHIDE_WAIT;
    }
    if (now>=s->deadline) {s->permitted=false;return VE_UNHIDE_REFUSE;}
    return VE_UNHIDE_WAIT;
}
typedef struct {
    int phase;
    double deadline;
    double not_before;
    unsigned hidden_matches;
    bool seen_hidden_mismatch;
    bool full_frame;
    unsigned order_retries;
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
// Ordered-out is not evidence that the window is unsafe to stage: a fully
// transparent native window can disappear from the onscreen list. Only
// retry after the caller validates every local safety invariant, at most
// twice under the ORIGINAL staging deadline. No missed observation can
// contribute a match. Never retry a known wrong layer or nonzero alpha.
enum { VE_ORDER_WAIT=0, VE_ORDER_RETRY=1, VE_ORDER_FAIL=-1 };
static inline bool ve_gate_order_transition(VERevealGate *g,double now) {
    if (g->phase!=VE_GATE_HIDDEN || now>=g->deadline) {
        g->phase=VE_GATE_UNSAFE;
        return false;
    }
    // Both order-out and an unsolicited order-in invalidate the previous
    // matching sample. Wait through the transaction before new evidence.
    g->hidden_matches=0;
    if (g->not_before<now+.2) g->not_before=now+.2;
    return true;
}
static inline int ve_gate_order_out(VERevealGate *g,VERevealObservation o,double now) {
    if (g->phase!=VE_GATE_HIDDEN || (o.have_alpha && o.alpha!=0) ||
        (o.have_layer && !o.layer_matches) || now>=g->deadline) {
        g->phase=VE_GATE_UNSAFE;
        return VE_ORDER_FAIL;
    }
    if (!ve_gate_probe_due(g,now)) return VE_ORDER_WAIT;
    if (g->order_retries>=2) {
        g->phase=VE_GATE_UNSAFE;
        return VE_ORDER_FAIL;
    }
    ++g->order_retries;
    g->full_frame=false;
    g->hidden_matches=0;
    g->not_before=now+.2;
    return VE_ORDER_RETRY;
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
