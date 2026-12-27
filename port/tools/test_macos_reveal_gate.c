#include <assert.h>
#include <stdio.h>
#include "../app/src/platform/macos_reveal_gate.h"
static VERevealObservation obs(bool level, double alpha) {return (VERevealObservation){true,true,level,alpha};}
int main(void) {
    VERevealGate g=ve_gate_begin(0);
    // Initial wrong normal layer may settle only if independently alpha-zero.
    assert(ve_gate_step(&g,obs(false,0),0)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(true,0),.1)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(true,0),.2)==VE_GATE_REVEALING);
    assert(ve_gate_step(&g,obs(true,0),.3)==VE_GATE_REVEALING);
    assert(ve_gate_step(&g,obs(true,1),.4)==VE_GATE_VERIFIED);
    assert(ve_gate_step(&g,obs(false,1),.5)==VE_GATE_UNSAFE);
    assert(ve_gate_step(&g,obs(true,1),.6)==VE_GATE_UNSAFE);
    // Wrong normal layer that persists is FAIL, never PASS or BLOCKED.
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,obs(false,0),0)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(false,0),3)==VE_GATE_UNSAFE);
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,obs(false,1),0)==VE_GATE_UNSAFE);
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,(VERevealObservation){0},3)==VE_GATE_BLOCKED);
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,obs(true,0),0)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(true,0),.1)==VE_GATE_REVEALING);
    assert(ve_gate_step(&g,(VERevealObservation){0},.2)==VE_GATE_BLOCKED);
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,obs(true,0),0)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(true,0),.1)==VE_GATE_REVEALING);
    assert(ve_gate_step(&g,obs(false,0),.2)==VE_GATE_UNSAFE);
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,obs(true,0),0)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(true,0),.1)==VE_GATE_REVEALING);
    assert(ve_gate_step(&g,obs(true,0),1.2)==VE_GATE_BLOCKED);
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,obs(true,0),0)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(true,0),.1)==VE_GATE_REVEALING);
    assert(ve_gate_step(&g,obs(true,1),1.2)==VE_GATE_BLOCKED);
    puts("PASS: alpha-zero staging, bounded hidden mismatch, dual proof, no visible evidence grace, sticky failures.");
    return 0;
}
