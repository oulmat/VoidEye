#include <assert.h>
#include <stdio.h>
#include "../app/src/platform/macos_reveal_gate.h"
static VERevealObservation obs(bool level, double alpha) {return (VERevealObservation){true,true,level,alpha};}
static VERevealGate tiny_proven(void) {
    VERevealGate g=ve_gate_begin(0);
    assert(!ve_gate_probe_due(&g,.199));
    assert(ve_gate_probe_due(&g,.201));
    assert(ve_gate_step(&g,obs(true,0),.1)==VE_GATE_HIDDEN);
    assert(g.hidden_matches==0 && !g.full_frame);
    assert(ve_gate_step(&g,obs(true,0),.21)==VE_GATE_HIDDEN);
    assert(!g.full_frame);
    assert(ve_gate_step(&g,obs(true,0),.31)==VE_GATE_HIDDEN);
    assert(g.full_frame && g.hidden_matches==0);
    assert(!ve_gate_probe_due(&g,.50)); // resize is independently staged again
    assert(ve_gate_step(&g,obs(true,0),.50)==VE_GATE_HIDDEN);
    assert(g.hidden_matches==0);
    return g;
}
static VERevealGate ready_to_reveal(void) {
    VERevealGate g=tiny_proven();
    assert(ve_gate_step(&g,obs(true,0),.52)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(true,0),.62)==VE_GATE_REVEALING);
    return g;
}
int main(void) {
    VERevealGate g=ready_to_reveal();
    assert(ve_gate_step(&g,obs(true,0),.70)==VE_GATE_REVEALING);
    assert(ve_gate_step(&g,obs(true,1),.80)==VE_GATE_VERIFIED);
    assert(ve_gate_step(&g,obs(false,1),.90)==VE_GATE_UNSAFE);
    assert(ve_gate_step(&g,obs(true,1),1.0)==VE_GATE_UNSAFE);
    // Initial normal layer may settle only if independently alpha-zero.
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,obs(false,0),.21)==VE_GATE_HIDDEN);
    assert(!g.full_frame);
    assert(ve_gate_step(&g,obs(true,0),.43)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(true,0),.53)==VE_GATE_HIDDEN && g.full_frame);
    assert(ve_gate_step(&g,obs(true,0),.75)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(true,0),.85)==VE_GATE_REVEALING);
    assert(ve_gate_step(&g,obs(true,1),.95)==VE_GATE_VERIFIED);
    // Persistent normal layer is FAIL, never PASS or BLOCKED.
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,obs(false,0),.21)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(false,0),3)==VE_GATE_UNSAFE);
    // Exact CI failure AFTER real commit delay: never expand, never reveal.
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,obs(false,1),.21)==VE_GATE_UNSAFE && !g.full_frame);
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,obs(false,1),.05)==VE_GATE_UNSAFE && !g.full_frame);
    // Full-frame transaction must also prove transparency and exact layer.
    g=tiny_proven();
    assert(ve_gate_step(&g,obs(false,1),.52)==VE_GATE_UNSAFE);
    g=tiny_proven();
    assert(ve_gate_step(&g,obs(false,0),.52)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(false,0),3)==VE_GATE_UNSAFE);
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,(VERevealObservation){0},3)==VE_GATE_BLOCKED);
    g=ready_to_reveal();
    assert(ve_gate_step(&g,(VERevealObservation){0},.70)==VE_GATE_BLOCKED);
    g=ready_to_reveal();
    assert(ve_gate_step(&g,obs(false,0),.70)==VE_GATE_UNSAFE);
    g=ready_to_reveal();
    assert(ve_gate_step(&g,obs(true,0),1.70)==VE_GATE_BLOCKED);
    g=ready_to_reveal();
    assert(ve_gate_step(&g,obs(true,1),1.70)==VE_GATE_BLOCKED);
    puts("PASS: delayed real commit, tiny then expanded transparent proof, CI opaque/wrong-layer failure, timeout, sticky visible failures.");
    return 0;
}
