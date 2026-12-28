/* Real X11 regression. Only launch through linux_x11_guard_smoke.sh, which
 * creates its own authenticated Xvfb server. Test injection never targets a
 * user's active session. Normal clients must receive genuine XTest clicks. */
#define _POSIX_C_SOURCE 200809L
#include <X11/Xlib.h>
#include <X11/Xatom.h>
#include <X11/Xutil.h>
#include <X11/extensions/shape.h>
#include <X11/extensions/XTest.h>
#include <errno.h>
#include <signal.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static Display *d;
static Window root, normal;
static Atom stacking, window_type, desktop_type;
static pid_t worker = -1;
static int control = -1, wm_error;
static const char *exe, *config_dir;
static void nap(void) { struct timespec t={0, 10000000}; nanosleep(&t,NULL); }
static double seconds(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (double)t.tv_sec+1e-9*t.tv_nsec;
}
static void cleanup(void) {
    if(control>=0){close(control); control=-1;}
    if(worker>0){kill(worker,SIGTERM); waitpid(worker,NULL,0); worker=-1;}
    if(d){XCloseDisplay(d);d=NULL;}
}
static void check(bool success, const char *reason) {
    if(!success){fprintf(stderr,"Linux X11 smoke: FAIL: %s\n",reason); exit(1);}
}
static int xerr(Display *unused, XErrorEvent *e) {
    (void)unused;
    wm_error=e->error_code;
    return 0;
}
static bool do_list(Atom property, Atom expected, Window target, unsigned long **items, unsigned long *n) {
    Atom type; int format; unsigned long rest; unsigned char *data=NULL;
    int r=XGetWindowProperty(d,target,property,0,4096,False,expected,&type,&format,n,&rest,&data);
    if(r!=Success||type!=expected||format!=32||rest!=0){if(data)XFree(data);return false;}
    *items=(unsigned long *)data; return true;
}

// Keep one live X11 connection while Openbox starts. Merely seeing an
// _NET_SUPPORTING_WM_CHECK atom does not prove a running, managing WM.
static bool wm_ready(Atom wm_check, Atom wm_selection, Atom supported) {
    if(XGetSelectionOwner(d,wm_selection)==None)return false;
    XWindowAttributes attr;
    if(!XGetWindowAttributes(d,root,&attr)||
       !(attr.all_event_masks&SubstructureRedirectMask))return false;
    unsigned long *ids=NULL,n=0;
    if(!do_list(wm_check,XA_WINDOW,root,&ids,&n))return false;
    Window support=n==1?(Window)ids[0]:None;
    if(ids)XFree(ids);
    if(support==None||support==root)return false;
    if(!do_list(wm_check,XA_WINDOW,support,&ids,&n))return false;
    bool reciprocal=n==1&&(Window)ids[0]==support;
    if(ids)XFree(ids);
    if(!reciprocal||!do_list(supported,XA_ATOM,root,&ids,&n))return false;
    bool supports_stacking=false;
    for(unsigned long i=0;i<n;++i)if(ids[i]==stacking)supports_stacking=true;
    if(ids)XFree(ids);
    return supports_stacking;
}

static void await_wm(void) {
    char selection_name[32];
    snprintf(selection_name,sizeof(selection_name),"WM_S%d",DefaultScreen(d));
    Atom wm_selection=XInternAtom(d,selection_name,False);
    Atom wm_check=XInternAtom(d,"_NET_SUPPORTING_WM_CHECK",False);
    Atom supported=XInternAtom(d,"_NET_SUPPORTED",False);
    double deadline=seconds()+20;
    while(seconds()<deadline) {
        if(wm_ready(wm_check,wm_selection,supported)){
            puts("PASS Openbox owns the WM selection and EWMH redirect is live");
            return;
        }
        nap();
    }
    check(false,"Openbox startup timed out before ICCCM/EWMH ownership and root redirect were established");
}

static bool clients(Window *wallpaper,int *background,int *foreground) {
    unsigned long *list=NULL,n=0;
    *wallpaper=None; *background=-1; *foreground=-1;
    if(!do_list(stacking,XA_WINDOW,root,&list,&n))return false;
    for(unsigned long i=0;i<n;++i) {
        Window w=(Window)list[i];
        if(w==normal)*foreground=(int)i;
        char *title=NULL;
        if(XFetchName(d,w,&title)&&title&&strcmp(title,"VoidEye Wallpaper")==0){
            *wallpaper=w;*background=(int)i;
        }
        if(title)XFree(title);
    }
    XFree(list);return true;
}
static Window frame(Window w) {
    Window outer=w, r,p,*children=NULL; unsigned int n;
    for(int i=0;i<12;++i) {
        if(!XQueryTree(d,outer,&r,&p,&children,&n))return None;
        if(children)XFree(children);
        if(p==root)return outer;
        if(p==None||p==outer)return None;
        outer=p;
    }
    return None;
}
static bool empty(Window w) {
    int count=0,ordering=0;
    XRectangle *r=XShapeGetRectangles(d,w,ShapeInput,&count,&ordering);
    bool ok=count>=0;
    for(int i=0;r&&i<count;++i)if(r[i].width&&r[i].height)ok=false;
    if(r)XFree(r);
    return ok;
}
static void launch(void) {
    int pipefd[2];
    check(pipe(pipefd)==0,"control lease pipe");
    worker=fork();check(worker>=0,"fork");
    if(worker==0) {
        close(pipefd[1]);
        if(dup2(pipefd[0],STDIN_FILENO)<0)_exit(126);
        close(pipefd[0]);
        setenv("VOIDEYE_CONTROL_PIPE","1",1);
        execl(exe,exe,"--wallpaper","--duration-ms","120000","--config-dir",config_dir,(char *)NULL);
        _exit(127);
    }
    control=pipefd[1]; close(pipefd[0]);
}
static int reap(double timeout) {
    double deadline=seconds()+timeout;
    while(seconds()<deadline){
        int status=0;
        pid_t ret=waitpid(worker,&status,WNOHANG);
        if(ret==worker){worker=-1;if(control>=0){close(control);control=-1;}return WIFEXITED(status)?WEXITSTATUS(status):128+WTERMSIG(status);}
        if(ret<0&&errno!=EINTR)return -1;
        nap();
    }
    return -1;
}
static bool red_eye_visible(void) {
    // The test config explicitly uses Original, with a red iris. The ordinary
    // foreground window is neutral gray. Count strong red samples of the *root*
    // framebuffer, requiring visible shader pixels rather than just map state.
    int sw=DisplayWidth(d,DefaultScreen(d)),sh=DisplayHeight(d,DefaultScreen(d));
    XImage *img=XGetImage(d,root,0,0,(unsigned int)sw,(unsigned int)sh,AllPlanes,ZPixmap);
    if(!img)return false;
    unsigned int red=0;
    for(int y=0;y<sh;y+=4)for(int x=0;x<sw;x+=4) {
        unsigned long p=XGetPixel(img,x,y);
        unsigned long r=(p>>16)&255u,g=(p>>8)&255u,b=p&255u;
        if(r>80&&r>2*g&&r>2*b)++red;
    }
    XDestroyImage(img);
    return red>=12;
}
static Window await_wallpaper(void) {
    double deadline=seconds()+25;
    while(seconds()<deadline) {
        int b,f; Window w;
        if(clients(&w,&b,&f)&&w!=None&&b>=0&&f>=0&&b<f) {
            XWindowAttributes attr;
            Window outer=frame(w);
            if(outer!=None&&XGetWindowAttributes(d,w,&attr)&&attr.map_state==IsViewable&&empty(w)&&empty(outer)){
                // Verify root really receives the point on uncovered desktop
                // after the reveal, not just a still-hidden client.
                int sx=DisplayWidth(d,DefaultScreen(d))-30,sy=DisplayHeight(d,DefaultScreen(d))-30;
                XTestFakeMotionEvent(d,-1,sx,sy,CurrentTime); XSync(d,False);
                int x,y,wx,wy; unsigned int mask; Window rr,child;
                if(XQueryPointer(d,root,&rr,&child,&x,&y,&wx,&wy,&mask)&&child==None&&red_eye_visible())return w;
            }
        }
        int status=0;
        pid_t ret=waitpid(worker,&status,WNOHANG);
        if(ret==worker){worker=-1;check(false,"wallpaper exited before safe desktop became visible");}
        nap();
    }
    check(false,"desktop shape/stack/root-pointer/visible eye readiness timed out");return None;
}
static void press_on_normal(void) {
    Window child;int x,y;XWindowAttributes attr;
    check(XGetWindowAttributes(d,normal,&attr)!=0,"normal client attrs");
    check(XTranslateCoordinates(d,normal,root,attr.width/2,attr.height/2,&x,&y,&child)!=0,"normal client placement");
    XSync(d,True);
    check(XTestFakeMotionEvent(d,-1,x,y,CurrentTime)!=0,"test pointer motion");
    XSync(d,False);
    check(XTestFakeButtonEvent(d,1,True,CurrentTime)!=0,"test press");
    XSync(d,False); nap(); nap(); nap();
    check(XTestFakeButtonEvent(d,1,False,CurrentTime)!=0,"test release");
    XSync(d,False);
    bool press=false,release=false; double deadline=seconds()+2;
    while(seconds()<deadline&&!(press&&release)){
        while(XPending(d)){
            XEvent e;XNextEvent(d,&e);
            if(e.type==ButtonPress&&e.xbutton.button==1&&e.xbutton.window==normal)press=true;
            if(e.type==ButtonRelease&&e.xbutton.button==1&&e.xbutton.window==normal)release=true;
        }
        if(!(press&&release))nap();
    }
    check(press&&release,"foreground client did not receive BOTH press and release");
}
static void retained_normal(void) {
    double deadline=seconds()+3;
    while(seconds()<deadline){
        int b,f;Window w;
        if(clients(&w,&b,&f)&&w==None&&f>=0){press_on_normal();return;}
        nap();
    }
    check(false,"wallpaper did not disappear leaving the original normal client");
}

int main(int argc,char **argv) {
    setvbuf(stdout,NULL,_IOLBF,0);
    check(argc==3&&getenv("VOIDEYE_ISOLATED_X11_SMOKE")&&strcmp(getenv("VOIDEYE_ISOLATED_X11_SMOKE"),"1")==0,
          "launch only via linux_x11_guard_smoke.sh on an isolated Xvfb");
    exe=argv[1];config_dir=argv[2];
    atexit(cleanup);
    XSetErrorHandler(xerr);
    d=XOpenDisplay(NULL);check(d!=NULL,"open isolated display");
    root=DefaultRootWindow(d);
    int event,error,major,minor;
    check(XTestQueryExtension(d,&event,&error,&major,&minor)!=0,"XTEST extension");
    stacking=XInternAtom(d,"_NET_CLIENT_LIST_STACKING",False);
    window_type=XInternAtom(d,"_NET_WM_WINDOW_TYPE",False);
    desktop_type=XInternAtom(d,"_NET_WM_WINDOW_TYPE_DESKTOP",False);
    normal=XCreateSimpleWindow(d,root,100,100,180,120,0,0,0x444444);
    Atom normal_type=XInternAtom(d,"_NET_WM_WINDOW_TYPE_NORMAL",False);
    XChangeProperty(d,normal,window_type,XA_ATOM,32,PropModeReplace,(unsigned char *)&normal_type,1);
    XClassHint class_hint={"voideye-foreground-fixture","VoidEyeRegression"};
    XSetClassHint(d,normal,&class_hint);
    XWMHints hints={0};
    hints.flags=InputHint|StateHint;
    hints.input=True;
    hints.initial_state=NormalState;
    XSetWMHints(d,normal,&hints);
    XStoreName(d,normal,"VoidEye regression foreground client");
    XSelectInput(d,normal,ButtonPressMask|ButtonReleaseMask|StructureNotifyMask);
    XMapWindow(d,normal); XSync(d,False);
    XWindowAttributes before;
    check(XGetWindowAttributes(d,normal,&before)&&before.map_state==IsViewable&&frame(normal)==normal,
          "ordinary fixture pre-mapped on root before starting the WM");
    const char *path=getenv("VOIDEYE_FIXTURE_READY_FILE");
    check(path&&*path,"private fixture readiness path");
    FILE *ready=fopen(path,"w");
    check(ready!=NULL,"write fixture readiness");
    fprintf(ready,"%#lx\n",normal);
    check(fclose(ready)==0,"close fixture readiness");
    puts("PASS ordinary window exists before WM startup");
    await_wm();
    double deadline=seconds()+15;
    bool managed=false;
    while(seconds()<deadline) {
        int b,f;Window w;
        XWindowAttributes normal_attr;
        if(clients(&w,&b,&f)&&f>=0&&XGetWindowAttributes(d,normal,&normal_attr)
           &&normal_attr.map_state==IsViewable&&frame(normal)!=None){
            managed=true;break;
        }
        nap();
    }
    if(!managed) {
        XWindowAttributes attr;
        if(XGetWindowAttributes(d,normal,&attr)) {
            fprintf(stderr,"ordinary fixture XID=%#lx map_state=%d override_redirect=%d outer=%#lx X11_error=%d\n",
                    normal,attr.map_state,attr.override_redirect,frame(normal),wm_error);
        }
    }
    check(managed,"WM failed to manage and map the ordinary foreground window");
    puts("PASS normal client is registered in the EWMH stack and viewable");

    press_on_normal();

    // Real normal shutdown and click pass-through during animation.
    launch();Window wallpaper=await_wallpaper();
    Window focus;int revert;
    XGetInputFocus(d,&focus,&revert);
    check(focus!=wallpaper&&focus!=frame(wallpaper),"wallpaper acquired keyboard focus");
    for(int i=0;i<8;++i)press_on_normal();
    puts("PASS 8 foreground press/release pairs with wallpaper mapped below");
    close(control);control=-1;
    check(reap(8)==0,"graceful control EOF");
    retained_normal();puts("PASS graceful shutdown keeps foreground window clickable");

    // Simulate a WM whose frame suddenly regains its ordinary input shape.
    // Only the disposable Xvfb fixture may touch this frame; application code
    // must detect the change and stop, NOT repair a foreign WM frame.
    launch();wallpaper=await_wallpaper();
    Window outer=frame(wallpaper);
    check(outer!=None,"frame before fault injection");
    double begin=seconds();wm_error=0;
    XShapeCombineMask(d,outer,ShapeInput,0,0,None,ShapeSet);
    XSync(d,False);check(wm_error==0&&!empty(outer),"inject nonempty frame input region");
    int status=reap(4);
    check(status>0&&status<126,"unsafe shape must lead to a deliberate nonzero exit");
    retained_normal();
    printf("PASS changed input region stopped wallpaper in %.0f ms; normal clicks intact\n",(seconds()-begin)*1000);

    // Desktop ownership is a compatibility boundary, never terminate or modify
    // that other desktop client, even to make an otherwise attractive image.
    Window owner=XCreateSimpleWindow(d,root,0,0,DisplayWidth(d,DefaultScreen(d)),DisplayHeight(d,DefaultScreen(d)),0,0,0);
    XChangeProperty(d,owner,window_type,XA_ATOM,32,PropModeReplace,(unsigned char *)&desktop_type,1);
    XStoreName(d,owner,"Synthetic desktop-manager owner");XMapWindow(d,owner);XSync(d,False);
    deadline=seconds()+4;managed=false;
    while(seconds()<deadline){unsigned long *ids=NULL,n=0;if(do_list(stacking,XA_WINDOW,root,&ids,&n)){for(unsigned long i=0;i<n;++i)if(ids[i]==owner)managed=true;XFree(ids);}if(managed)break;nap();}
    check(managed,"desktop manager fixture visible to WM");
    launch();check(reap(20)==1,"occupied desktop monitor must be refused");
    XWindowAttributes attr;check(XGetWindowAttributes(d,owner,&attr)&&attr.map_state==IsViewable,"other desktop manager preserved");
    XDestroyWindow(d,owner);XSync(d,False);
    retained_normal();puts("PASS desktop-manager conflict refused without modifying its window");
    puts("PASS isolated Linux desktop guard regression");
    return 0;
}
