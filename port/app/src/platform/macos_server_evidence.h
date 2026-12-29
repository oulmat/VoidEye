#ifndef VOIDEYE_MACOS_SERVER_EVIDENCE_H
#define VOIDEYE_MACOS_SERVER_EVIDENCE_H
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#include <math.h>
#include <stdint.h>
#include <unistd.h>
#include "macos_reveal_gate.h"

typedef struct {
    VERevealObservation obs;
    NSInteger layer;
    bool onscreen;
    const char *reason;
} VEServerEvidence;

// Never enumerate a desktop or read its pixels, titles, or other window
// metadata. A local NSWindow number is a candidate, not an unconditional
// global ID: require the exactly matching WindowServer ID and owner PID.
static inline VEServerEvidence ve_server_evidence(NSWindow *w, NSInteger expected) {
    VEServerEvidence e = {.reason="invalid local window number"};
    NSInteger number = w.windowNumber;
    if (number<=0 || (uint64_t)number>UINT32_MAX) return e;
    CGWindowID candidate=(CGWindowID)number;
    const void *value=(const void *)(uintptr_t)candidate;
    CFArrayRef ids=CFArrayCreate(kCFAllocatorDefault,&value,1,NULL);
    if (!ids) {e.reason="cannot allocate candidate ID";return e;}
    NSArray *rows=CFBridgingRelease(CGWindowListCreateDescriptionFromArray(ids));
    CFRelease(ids);
    e.reason="no WindowServer metadata for candidate ID";
    for (id row in rows) {
        if (![row isKindOfClass:NSDictionary.class]) continue;
        NSDictionary *record=row;
        NSNumber *actual=record[(__bridge NSString *)kCGWindowNumber];
        NSNumber *owner=record[(__bridge NSString *)kCGWindowOwnerPID];
        if (![actual isKindOfClass:NSNumber.class] || ![owner isKindOfClass:NSNumber.class] ||
            actual.unsignedIntValue!=candidate || owner.longLongValue!=getpid()) {
            e.reason="candidate ID/owner did not prove identity";
            continue;
        }
        NSNumber *reported=record[(__bridge NSString *)kCGWindowLayer];
        NSNumber *alpha=record[(__bridge NSString *)kCGWindowAlpha];
        NSNumber *visible=record[(__bridge NSString *)kCGWindowIsOnscreen];
        if ([reported isKindOfClass:NSNumber.class]) {
            e.layer=reported.integerValue;
            e.obs.have_layer=true;
            e.obs.layer_matches=e.layer==expected;
        }
        if ([alpha isKindOfClass:NSNumber.class]) {
            e.obs.alpha=alpha.doubleValue;
            e.obs.have_alpha=isfinite(e.obs.alpha) && e.obs.alpha>=0 && e.obs.alpha<=1;
        }
        e.onscreen=[visible isKindOfClass:NSNumber.class] && visible.boolValue;
        e.reason=e.obs.have_layer && e.obs.have_alpha ? "own layer and alpha" : "own layer/alpha incomplete";
        return e;
    }
    return e;
}
#endif
