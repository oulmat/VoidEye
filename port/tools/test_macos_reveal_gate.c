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
    // Prohibited->Accessory can leave the entire new application hidden.
    // Exactly one initial nonactivating unhide; no visible/user-hide recovery.
    VEStartupVisibility startup={0};
    ve_startup_prepare(&startup,false);
    assert(ve_startup_hidden(&startup,true,0,true)==VE_UNHIDE_REFUSE);
    startup=(VEStartupVisibility){0};
    ve_startup_prepare(&startup,true);
    assert(ve_startup_hidden(&startup,false,0,true)==VE_UNHIDE_REFUSE);
    assert(ve_startup_hidden(&startup,true,.1,true)==VE_UNHIDE_REFUSE);
    startup=(VEStartupVisibility){0};
    ve_startup_prepare(&startup,true);
    // Before any window/GPU creation, request once. Do not lose the
    // acknowledgement window merely because create() blocks on GPU setup.
    assert(ve_startup_hidden(&startup,true,0,false)==VE_UNHIDE_REQUEST);
    assert(ve_startup_hidden(&startup,true,4,false)==VE_UNHIDE_WAIT && startup.deadline==0);
    assert(ve_startup_hidden(&startup,true,4.1,true)==VE_UNHIDE_WAIT);
    assert(ve_startup_hidden(&startup,true,4.5,true)==VE_UNHIDE_WAIT);
    assert(ve_startup_hidden(&startup,true,4.71,true)==VE_UNHIDE_REFUSE);
    startup=(VEStartupVisibility){0};
    ve_startup_prepare(&startup,true);
    assert(ve_startup_hidden(&startup,true,0,true)==VE_UNHIDE_REQUEST);
    ve_startup_observe_unhidden(&startup);
    assert(ve_startup_hidden(&startup,true,.2,true)==VE_UNHIDE_REFUSE);
    startup=(VEStartupVisibility){0};
    ve_startup_prepare(&startup,true);
    ve_startup_disarm(&startup); // any output enters opacity commit
    assert(ve_startup_hidden(&startup,true,.2,true)==VE_UNHIDE_REFUSE);
    startup=(VEStartupVisibility){0};
    ve_startup_prepare(&startup,true);
    ve_startup_prepare(&startup,false); // later recreate/hotplug/reload
    assert(ve_startup_hidden(&startup,true,.2,true)==VE_UNHIDE_REFUSE);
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
    // Ordering loss cannot re-use the matching observation before the loss,
    // even if the native window returns spontaneously.
    g=ve_gate_begin(0);
    assert(ve_gate_step(&g,obs(true,0),.21)==VE_GATE_HIDDEN && g.hidden_matches==1);
    assert(ve_gate_order_transition(&g,.25) && g.hidden_matches==0);
    assert(ve_gate_order_transition(&g,.34) && !ve_gate_probe_due(&g,.50));
    assert(ve_gate_step(&g,obs(true,0),.50)==VE_GATE_HIDDEN && g.hidden_matches==0);
    assert(ve_gate_step(&g,obs(true,0),.55)==VE_GATE_HIDDEN && !g.full_frame);
    assert(ve_gate_step(&g,obs(true,0),.65)==VE_GATE_HIDDEN && g.full_frame);
    // The full-size transparent window may order out as well. Restart from
    // tiny with no prior proof, same deadline, and a real commit delay.
    g=tiny_proven();
    assert(ve_gate_order_transition(&g,.55));
    assert(ve_gate_order_out(&g,(VERevealObservation){0},.70)==VE_ORDER_WAIT);
    assert(ve_gate_order_out(&g,(VERevealObservation){0},.76)==VE_ORDER_RETRY);
    assert(g.order_retries==1 && !g.full_frame && g.hidden_matches==0 && g.deadline==3);
    assert(ve_gate_step(&g,obs(true,0),.90)==VE_GATE_HIDDEN && g.hidden_matches==0);
    assert(ve_gate_step(&g,obs(true,0),.97)==VE_GATE_HIDDEN && !g.full_frame);
    assert(ve_gate_step(&g,obs(true,0),1.07)==VE_GATE_HIDDEN && g.full_frame);
    assert(ve_gate_step(&g,obs(true,0),1.28)==VE_GATE_HIDDEN);
    assert(ve_gate_step(&g,obs(true,0),1.38)==VE_GATE_REVEALING);
    assert(ve_gate_step(&g,obs(true,1),1.48)==VE_GATE_VERIFIED);
    // At most two tiny re-orders, missing evidence is never a reveal.
    g=ve_gate_begin(0);
    assert(ve_gate_order_out(&g,(VERevealObservation){0},.21)==VE_ORDER_RETRY);
    assert(ve_gate_order_out(&g,(VERevealObservation){0},.43)==VE_ORDER_RETRY);
    assert(ve_gate_order_out(&g,(VERevealObservation){0},.64)==VE_ORDER_FAIL);
    assert(g.phase==VE_GATE_UNSAFE && g.deadline==3 && !g.full_frame);
    g=ve_gate_begin(0);
    assert(ve_gate_order_out(&g,obs(true,0),3)==VE_ORDER_FAIL && g.order_retries==0);
    g=ve_gate_begin(0);
    assert(!ve_gate_order_transition(&g,3));
    g=ve_gate_begin(0);
    assert(ve_gate_order_out(&g,obs(false,0),.21)==VE_ORDER_FAIL);
    g=ve_gate_begin(0);
    assert(ve_gate_order_out(&g,obs(true,1),.21)==VE_ORDER_FAIL);
    g=ready_to_reveal();
    assert(ve_gate_order_out(&g,obs(true,0),.70)==VE_ORDER_FAIL && g.order_retries==0);
    g=ready_to_reveal();
    assert(ve_gate_step(&g,obs(true,1),.70)==VE_GATE_VERIFIED);
    assert(ve_gate_order_out(&g,obs(true,0),.80)==VE_ORDER_FAIL && g.order_retries==0);
    puts("PASS: one initial nonactivating app-unhide, bounded ACK, no post-commit/later-hide recovery, delayed commit, tiny/expanded proof, opaque/wrong-layer failure, bounded ordered-out recovery, stale proof reset, timeout and sticky visible failures.");
    return 0;
}
