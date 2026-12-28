// Settings-only native menu-bar extra and optional macOS 13+ Login Item.
// Never called by the wallpaper helper (its activation policy is untouched).
#import <AppKit/AppKit.h>
#import <ServiceManagement/ServiceManagement.h>
#import <dispatch/dispatch.h>
#include <stdio.h>
#include <stdint.h>
#include <stdbool.h>

static NSString *const kMainID=@"io.github.oulmat.voideye";
static NSString *const kLoginID=@"io.github.oulmat.voideye.login";
typedef void (*Action)(void *context, int action);

static void ve_error(char *out,size_t cap,NSString *message) {
    if (out && cap) snprintf(out,cap,"%s",message.UTF8String ?: "macOS session error");
}

@interface VEStatusController : NSObject
@property(nonatomic,strong) NSStatusItem *item;
@property(nonatomic,strong) NSMenu *menu;
@property(nonatomic,strong) NSArray<NSMenuItem*> *choices;
@property(nonatomic,assign) Action callback;
@property(nonatomic,assign) void *context;
- (void)clicked:(NSMenuItem*)item;
- (void)syncRussian:(BOOL)ru running:(BOOL)running;
@end
@implementation VEStatusController
- (void)clicked:(NSMenuItem *)item {
    if (item.enabled && self.callback && item.tag>=1 && item.tag<=4) {
        self.callback(self.context,(int)item.tag);
    }
}
- (void)syncRussian:(BOOL)ru running:(BOOL)running {
    NSArray *titles=ru ? @[@"Открыть настройки",@"Запустить обои",@"Остановить обои",@"Выход"]
                      : @[@"Show settings",@"Start wallpaper",@"Stop wallpaper",@"Quit"];
    for (NSUInteger i=0;i<self.choices.count;i++) self.choices[i].title=titles[i];
    self.choices[1].enabled=!running;
    self.choices[2].enabled=running;
}
@end

void *ve_mac_session_tray_create(void *ctx, Action callback) {
    @autoreleasepool {
        if (![NSThread isMainThread] || !NSApp || !callback) return NULL;
        VEStatusController *c=nil;
        @try {
            c=[VEStatusController new];
            c.context=ctx; c.callback=callback;
            c.item=[[NSStatusBar systemStatusBar] statusItemWithLength:NSSquareStatusItemLength];
            if (!c.item || !c.item.button) {
                if (c.item) [[NSStatusBar systemStatusBar] removeStatusItem:c.item];
                return NULL;
            }
            c.item.button.toolTip=@"VoidEye";
            if (@available(macOS 11.0,*)) {
                NSImage *eye=[NSImage imageWithSystemSymbolName:@"eye.fill" accessibilityDescription:@"VoidEye"];
                eye.template=YES;
                c.item.button.image=eye;
            }
            if (!c.item.button.image) c.item.button.title=@"◉";
            c.menu=[[NSMenu alloc] initWithTitle:@"VoidEye"];
            c.menu.autoenablesItems=NO;
            NSMutableArray *choices=[NSMutableArray arrayWithCapacity:4];
            for (int i=1;i<=4;i++) {
                NSMenuItem *n=[[NSMenuItem alloc] initWithTitle:@"" action:@selector(clicked:) keyEquivalent:@""];
                n.target=c; n.tag=i;
                [c.menu addItem:n]; [choices addObject:n];
            }
            c.choices=choices; [c syncRussian:NO running:NO];
            c.item.menu=c.menu;
            return (__bridge_retained void*)c;
        } @catch(NSException *exception) {
            if (c.item) [[NSStatusBar systemStatusBar] removeStatusItem:c.item];
            NSLog(@"VoidEye menu bar unavailable: %@",exception.reason); return NULL;
        }
    }
}

void ve_mac_session_tray_sync(void *ptr,bool ru,bool running) {
    if (ptr && [NSThread isMainThread]) {
        VEStatusController *c=(__bridge VEStatusController*)ptr;
        @try { [c syncRussian:ru running:running]; }
        @catch(NSException *exception) { NSLog(@"VoidEye menu update: %@", exception.reason); }
    }
}
void ve_mac_session_tray_destroy(void *ptr) {
    if (!ptr) return;
    // Console's construction/update/drop are in eframe's main event loop.
    VEStatusController *c=(__bridge_transfer VEStatusController*)ptr;
    c.callback=NULL; c.context=NULL;
    @try {
        for (NSMenuItem *n in c.choices) { n.target=nil; n.action=NULL; }
        c.item.menu=nil;
        [[NSStatusBar systemStatusBar] removeStatusItem:c.item];
    } @catch(NSException *exception) { NSLog(@"VoidEye menu cleanup: %@",exception.reason); }
}
void ve_mac_session_show(void) {
    if ([NSThread isMainThread] && NSApp) {
        // Explicit click on the menu's Show Settings, never called at login or
        // inside the wallpaper helper. The wallpaper's focus guard still applies.
        @try {
            if (@available(macOS 14.0,*)) [NSApp activate];
            else [NSApp activateIgnoringOtherApps:YES];
        }
        @catch(NSException *exception) { NSLog(@"VoidEye menu activation: %@",exception.reason); }
    }
}

// 0=not registered, 1=enabled, 2=requiresApproval, -1=unavailable.
static int ve_service_status(SMAppService *service) API_AVAILABLE(macos(13.0));
static int ve_service_status(SMAppService *service) {
    switch (service.status) {
        case SMAppServiceStatusNotRegistered: return 0;
        case SMAppServiceStatusEnabled: return 1;
        case SMAppServiceStatusRequiresApproval: return 2;
        default: return -1;
    }
}
static SMAppService *ve_service(void) API_AVAILABLE(macos(13.0));
static SMAppService *ve_service(void) {
    NSBundle *bundle=NSBundle.mainBundle;
    if (![bundle.bundleIdentifier isEqualToString:kMainID]) return nil;
    NSURL *url=[bundle.bundleURL URLByAppendingPathComponent:@"Contents/Library/LoginItems/VoidEyeLogin.app"];
    NSBundle *helper=[NSBundle bundleWithURL:url];
    if (![helper.bundleIdentifier isEqualToString:kLoginID] ||
        !helper.executablePath || ![NSFileManager.defaultManager isExecutableFileAtPath:helper.executablePath]) return nil;
    return [SMAppService loginItemServiceWithIdentifier:kLoginID];
}

int ve_mac_session_status(void) {
    @autoreleasepool {
        if (@available(macOS 13.0,*)) {
            @try { SMAppService *s=ve_service(); return s ? ve_service_status(s) : -1; }
            @catch(NSException *exception) { return -1; }
        }
        return -1;
    }
}
int ve_mac_session_change(bool on,char *out,size_t cap) {
    @autoreleasepool {
        if (@available(macOS 13.0,*)) {
            @try {
                SMAppService *s=ve_service();
                if (s) {
                    int current=ve_service_status(s);
                    if (current<0) {ve_error(out,cap,@"Login helper unavailable"); return -1;}
                    if ((on && current!=0) || (!on && current==0)) return 0;
                    NSError *error=nil;
                    BOOL ok=on ? [s registerAndReturnError:&error] : [s unregisterAndReturnError:&error];
                    // Apple's register() may report denied while awaiting the user's
                    // approval. Preserve actual status separately from errors.
                    if (ok || (on && ve_service_status(s)==2)) return 0;
                    ve_error(out,cap,error.localizedDescription ?: @"Could not change Login Item");
                    return -1;
                }
            } @catch(NSException *exception) {ve_error(out,cap,exception.reason);return -1;}
        }
        ve_error(out,cap,@"Login Items require a complete VoidEye.app on macOS 13 or later");
        return -1;
    }
}
void ve_mac_session_open_login_settings(void) {
    if (@available(macOS 13.0,*)) {
        @try { [SMAppService openSystemSettingsLoginItems]; }
        @catch(NSException *exception) { NSLog(@"VoidEye Login Items: %@",exception.reason); }
    }
}

// Dedicated LoginItem identity only; registration may invoke this immediately,
// so an existing settings process is a no-op. No activation of wallpaper here.
int ve_mac_session_launch_controller(void) {
    @autoreleasepool {
      @try {
        if (@available(macOS 13.0,*)) {
            NSBundle *me=NSBundle.mainBundle;
            if (![me.bundleIdentifier isEqualToString:kLoginID]) return 0;
            NSURL *loginItems=[me.bundleURL URLByDeletingLastPathComponent];
            NSURL *library=[loginItems URLByDeletingLastPathComponent];
            NSURL *contents=[library URLByDeletingLastPathComponent];
            NSURL *outer=[contents URLByDeletingLastPathComponent];
            if (![loginItems.lastPathComponent isEqualToString:@"LoginItems"] ||
                ![library.lastPathComponent isEqualToString:@"Library"] ||
                ![contents.lastPathComponent isEqualToString:@"Contents"] ||
                ![outer.pathExtension isEqualToString:@"app"]) return 0;
            NSBundle *app=[NSBundle bundleWithURL:outer];
            if (![app.bundleIdentifier isEqualToString:kMainID] ||
                ![NSFileManager.defaultManager isExecutableFileAtPath:app.executablePath ?: @""]) return 0;
            for (NSRunningApplication *a in [NSRunningApplication runningApplicationsWithBundleIdentifier:kMainID])
                if (!a.terminated) return 0;
            NSWorkspaceOpenConfiguration *options=[NSWorkspaceOpenConfiguration configuration];
            options.activates=NO; options.createsNewApplicationInstance=NO;
            options.arguments=@[@"--session-start"];
            dispatch_semaphore_t done=dispatch_semaphore_create(0);
            [NSWorkspace.sharedWorkspace openApplicationAtURL:outer configuration:options completionHandler:^(NSRunningApplication *a,NSError *error) {
                if (!a || error) NSLog(@"VoidEye login launch failed: %@",error);
                dispatch_semaphore_signal(done);
            }];
            NSDate *end=[NSDate dateWithTimeIntervalSinceNow:8.0];
            while (dispatch_semaphore_wait(done,DISPATCH_TIME_NOW)!=0 && [end timeIntervalSinceNow]>0)
                [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
        }
      } @catch(NSException *exception) { NSLog(@"VoidEye login launch failed: %@",exception.reason); }
        // Do not invite a crash/relaunch loop on an unsupported or stale install.
        return 0;
    }
}
