// Native-independent regression tests for the fixture's evidence policy.
#include <assert.h>
#include <stdio.h>
#include "macos_host_smoke_policy.h"

int main(void) {
    VEHostEvidence e = ve_host_begin(1,2);
    ve_host_focus(&e,2,false,false);
    ve_host_layer(&e,VE_LEVEL_MISSING);
    assert(ve_host_exit(&e)==77);
    ve_host_layer(&e,VE_LEVEL_MATCH);
    assert(ve_host_exit(&e)==77); // one observation insufficient
    ve_host_layer(&e,VE_LEVEL_MATCH);
    assert(ve_host_exit(&e)==0);
    ve_host_layer(&e,VE_LEVEL_MISSING);
    assert(ve_host_exit(&e)==77); // final evidence must still be valid

    e=ve_host_begin(1,2);
    ve_host_layer(&e,VE_LEVEL_MISMATCH);
    ve_host_layer(&e,VE_LEVEL_MATCH);
    ve_host_layer(&e,VE_LEVEL_MATCH);
    assert(ve_host_exit(&e)==1); // witnessed mismatch is sticky

    for (int cause=0; cause<3; ++cause) {
        e=ve_host_begin(1,2);
        ve_host_layer(&e,VE_LEVEL_MATCH);
        ve_host_layer(&e,VE_LEVEL_MATCH);
        ve_host_focus(&e,cause==0?1:2,cause==1,cause==2);
        ve_host_focus(&e,2,false,false);
        assert(ve_host_exit(&e)==1); // self foreground, active or key cannot be erased
    }

    e=ve_host_begin(1,2);
    ve_host_focus(&e,3,false,false);
    ve_host_focus(&e,2,false,false);
    ve_host_layer(&e,VE_LEVEL_MATCH);
    ve_host_layer(&e,VE_LEVEL_MATCH);
    assert(ve_host_exit(&e)==77); // external foreground changed

    e=ve_host_begin(1,0);
    ve_host_focus(&e,2,false,false);
    ve_host_layer(&e,VE_LEVEL_MATCH);
    ve_host_layer(&e,VE_LEVEL_MATCH);
    assert(ve_host_exit(&e)==77); // no prelaunch baseline
    ve_host_focus(&e,1,true,false);
    assert(ve_host_exit(&e)==1); // genuine failure overrides uncertainty

    e=ve_host_begin(1,2);
    ve_host_focus(&e,0,false,false);
    ve_host_layer(&e,VE_LEVEL_MATCH);
    ve_host_layer(&e,VE_LEVEL_MATCH);
    assert(ve_host_exit(&e)==77); // missing foreground sample

    puts("PASS: missing/delayed evidence, stable foreground, fail-closed mismatch, transient focus, and external changes.");
    return 0;
}
