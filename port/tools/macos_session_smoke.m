// Read-only Login Item query and real native menu construction/dispatch.
// This probe does NOT register or unregister anything; no login database writes.
#import "../app/src/platform/macos_session.m"
static int last;
static void capture(void *ctx,int action) {
    if (ctx==&last) last=action;
}
#define CHECK(c) do { if (!(c)) { fprintf(stderr,"FAIL: %s\n",#c); return 1; } } while (0)
int main(void) {
    @autoreleasepool {
        CHECK(ve_mac_session_status()==-1); // unbundled: cannot register
        @try {
            [NSApplication sharedApplication];
            [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
            void *tray=ve_mac_session_tray_create(&last,capture);
            if (!tray) {fprintf(stderr,"BLOCKED: native status bar unavailable\n");return 77;}
            VEStatusController *c=(__bridge VEStatusController*)tray;
            CHECK(c.item.menu==c.menu && c.choices.count==4);
            CHECK([c.choices[0].title isEqualToString:@"Show settings"]);
            CHECK(c.choices[1].enabled && !c.choices[2].enabled);
            [c clicked:c.choices[2]]; CHECK(last==0);
            [c clicked:c.choices[0]]; CHECK(last==1);
            [c clicked:c.choices[1]]; CHECK(last==2);
            ve_mac_session_tray_sync(tray,true,true);
            CHECK([c.choices[0].title isEqualToString:@"Открыть настройки"]);
            CHECK(!c.choices[1].enabled && c.choices[2].enabled);
            [c clicked:c.choices[2]]; CHECK(last==3);
            [c clicked:c.choices[3]]; CHECK(last==4);
            ve_mac_session_tray_destroy(tray);
            CHECK(c.callback==NULL && c.context==NULL);
        } @catch(NSException *e) {
            fprintf(stderr,"BLOCKED: %s\n",e.reason.UTF8String ?: "AppKit unavailable");return 77;
        }
        puts("PASS macOS menu bar: native status item, bilingual menu, disabled actions, callback and cleanup; read-only login capability checked");
        return 0;
    }
}
