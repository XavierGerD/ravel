/* Real CoreGraphics renderer and AppKit lifecycle tests, compiled by test_mac_native.py. */
#import "../macos/score_mac/appkit/score_mac.m"
#import <ImageIO/ImageIO.h>
#include <assert.h>

static void write_png(ScoreMacState *s, int w, int h, NSString *path)
{
    CGColorSpaceRef rgb=CGColorSpaceCreateDeviceRGB();
    CGContextRef c=CGBitmapContextCreate(NULL,w,h,8,0,rgb,(CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(rgb); assert(c);
    CGContextTranslateCTM(c,0,h); CGContextScaleCTM(c,1,-1);
    score_mac_render(s,c);
    CGImageRef image=CGBitmapContextCreateImage(c);
    CGImageDestinationRef out=CGImageDestinationCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:path],CFSTR("public.png"),1,NULL);
    assert(out); CGImageDestinationAddImage(out,image,NULL); assert(CGImageDestinationFinalize(out));
    CFRelease(out); CGImageRelease(image); CGContextRelease(c);
}
static void fixture(NSString *path)
{
    CTFontRef music=sv_font("Opus Std",12,NO,NO,YES);
    NSString *family=CFBridgingRelease(CTFontCopyFamilyName(music));
    if(![family isEqualToString:@"Opus Std"]) {
        fprintf(stderr,"Opus Std unavailable to CoreText (resolved to %s). Run with access to macOS font services.\n",family.UTF8String);
        exit(3);
    }
    ScoreMacState *s=score_mac_new();
    score_mac_scene(s,"G 1 100 100 0 0 1 0.5 20\nB 0.2 0.2 0.2\nW 1 1 1\nI 1 10 10 7");
    score_mac_line(s,7,"C 0 0 0 1\nR 0 0 60 0.1\nR 0 10 60 0.1\nR 0 20 60 0.1\n"
        "K 0 0 30 40\nC 1 0 0 1\nR 20 25 30 5\nU\nR 40 35 5 5\n"
        "C 0 0 0 1\nE Opus_Std 12 0 0 15 10 c593\nE Opus_Std 12 0 0 25 20 6a\n"
        "T Arial 10 1 1 0 50 54657374\n");
    score_mac_overlay(s,"P 1\nC 0 1 0 1\nR 80 80 5 5\nW\nC 0 0 1 1\nR 1 1 4 4");
    score_mac_set_view(s,0,0,1);
    score_mac_size(s,120,120); score_mac_place(s,0,0,120,120);
    write_png(s,120,120,path);
    score_mac_free(s);
}
static void dump(NSString *input,NSString *output)
{
    NSString *data=[NSString stringWithContentsOfFile:input encoding:NSUTF8StringEncoding error:nil]; assert(data);
    ScoreMacState *s=score_mac_new();
    NSMutableString *block=[NSMutableString new]; NSString *section=@""; int id=0,x=0,y=0,w=800,h=600,fw=0,fh=0;
    for(NSString *line in [[data stringByAppendingString:@"\n@end"] componentsSeparatedByString:@"\n"]) {
        if([line hasPrefix:@"@"]) {
            if([section isEqualToString:@"scene"])score_mac_scene(s,block.UTF8String);
            if([section isEqualToString:@"line"])score_mac_line(s,id,block.UTF8String);
            if([section isEqualToString:@"overlay"])score_mac_overlay(s,block.UTF8String);
            block=[NSMutableString new]; section=@"";
            if([line isEqualToString:@"@scene"])section=@"scene";
            if([line isEqualToString:@"@overlay"])section=@"overlay";
            if([line hasPrefix:@"@line "]) { section=@"line";id=[[line substringFromIndex:6] intValue]; }
            if([line hasPrefix:@"@view "]) { double sx,sy,sp; assert(sscanf(line.UTF8String+6,"%lf %lf %lf %d %d",&sx,&sy,&sp,&w,&h)==5);score_mac_set_view(s,sx,sy,sp); }
            if([line hasPrefix:@"@window "]) assert(sscanf(line.UTF8String+8,"%d %d %d %d",&x,&y,&fw,&fh)==4);
        } else [block appendFormat:@"%@\n",line];
    }
    if(!fw) { fw=w; fh=h; }
    score_mac_size(s,fw,fh); score_mac_place(s,x,y,w,h);
    write_png(s,fw,fh,output); score_mac_free(s);
}

/* SWELL's side of the window, what score_window.m asks of it: a dialog (its view flipped, in an NSWindow of its
   own), shown, destroyed (with the message SWELL sends then). */
@interface FakeSwellView : NSView @end
@implementation FakeSwellView
- (BOOL)isFlipped { return YES; }
@end
static NSView *swell_view; static NSWindow *swell_window; static char swell_title[64];
static intptr_t (*swell_proc)(void *,unsigned,intptr_t,intptr_t);
static void *swell_create(void *head,const char *res,void *parent,intptr_t (*proc)(void *,unsigned,intptr_t,intptr_t),intptr_t param)
{
    (void)head;(void)parent;(void)param; assert(res==(const char *)(intptr_t)0x400001);
    swell_window=[[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,300,200)
        styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
    swell_window.releasedWhenClosed=NO;
    swell_view=[[FakeSwellView alloc] initWithFrame:NSMakeRect(0,0,300,200)];
    swell_window.contentView=swell_view; swell_proc=proc;
    return (__bridge void *)swell_view;
}
static BOOL swell_text(void *h,int idx,const char *t) { (void)h;(void)idx;snprintf(swell_title,sizeof swell_title,"%s",t);return YES; }
static void swell_show(void *h,int cmd) { (void)h;(void)cmd;[swell_window orderFront:nil]; }
static void swell_destroy(void *h) { swell_proc(h,2,0,0);[swell_window close];swell_view=nil;swell_window=nil; }
static void *swell(const char *name)
{
    if(!strcmp(name,"SWELL_CreateDialog"))return (void *)swell_create;
    if(!strcmp(name,"SetDlgItemText"))return (void *)swell_text;
    if(!strcmp(name,"ShowWindow"))return (void *)swell_show;
    if(!strcmp(name,"DestroyWindow"))return (void *)swell_destroy;
    return NULL;
}
static int fake_register(const char *name,void *p);
#define OPEN "{\"op\":\"open\",\"title\":\"Score Editor\",\"dock\":0,\"x\":100,\"y\":100,\"w\":640,\"h\":480,\"bg\":0}"
static NSEvent *mouse(NSEventType type,NSEventModifierFlags flags)
{
    return [NSEvent mouseEventWithType:type location:NSZeroPoint modifierFlags:flags timestamp:0
        windowNumber:sv_view.window.windowNumber context:nil eventNumber:1 clickCount:1 pressure:1];
}
static void host(void)
{
    [NSApplication sharedApplication];
    score_window_register(fake_register,NULL,swell,NULL);
    score_mac_register(fake_register);
    assert(!sv_attach());                          /* (no window yet) */
    assert(strstr(score_mac_window(OPEN),"\"open\":true") && !strcmp(swell_title,"Score Editor"));
    NSView *parent=score_window_view(); assert(parent && parent.superview==swell_view);
    assert(NSEqualSizes(parent.bounds.size,NSMakeSize(640,480)));
    NSSize px=[parent convertSizeToBacking:parent.bounds.size];
    assert(sv_attach());
    ScoreMacView *first=sv_view;
    assert(sv_attach() && first==sv_view);
    sv_set_rect(40,30,px.width-40,px.height-30);
    assert(!sv_view.hidden && sv_view.flipped);
    NSSize actual=[sv_view convertSizeToBacking:sv_view.bounds.size];
    assert(fabs(actual.width-px.width)<1 && fabs(actual.height-px.height)<1);   /* (the window covered, the score in it) */
    assert([sv_view hitTest:NSMakePoint(50,50)]==nil);
    sv_scene("G 3 595 842 24 20 5 1.5 30\nI 1 20 20 1");
    sv_line(1,"C 0 0 0 1\nR 0 0 200 0.1");assert(sv_has_line(1));
    sv_set_view(10,20,8);double x,y,sp;int changed;sv_get_view(&x,&y,&sp,&changed);
    assert(x==10 && y==20 && sp==8 && !changed);
    assert(!sv_navigate_event(mouse(NSEventTypeLeftMouseDown,0),NSMakePoint(100,100)));
    assert(!sv_navigate_event(mouse(NSEventTypeRightMouseDown,0),NSMakePoint(100,100)));
    assert(sv_navigate_event(mouse(NSEventTypeLeftMouseDown,NSEventModifierFlagOption),NSMakePoint(100,100)));
    assert(sv_panning);
    assert(sv_navigate_event(mouse(NSEventTypeLeftMouseDragged,NSEventModifierFlagOption),NSMakePoint(90,80)));
    sv_get_view(&x,&y,&sp,&changed); assert(x==20 && y==40 && changed);
    assert(sv_navigate_event(mouse(NSEventTypeLeftMouseUp,0),NSMakePoint(90,80)));assert(!sv_panning);
    CGEventRef scroll=CGEventCreateScrollWheelEvent(NULL,kCGScrollEventUnitLine,1,-1);
    assert(sv_navigate_event([NSEvent eventWithCGEvent:scroll],NSMakePoint(100,100)));CFRelease(scroll);
    sv_get_view(&x,&y,&sp,&changed); assert(y>40 && changed);
    [sv_view displayIfNeeded];
    sv_set_rect(0,0,0,0);assert(!sv_view.hidden);
    [swell_window setContentSize:NSMakeSize(700,480)];           /* (resized: the same view, over all of it) */
    assert(sv_attach() && first==sv_view && NSEqualSizes(sv_view.bounds.size,NSMakeSize(700,480)));
    swell_view.hidden=YES;assert(!sv_attach());
    swell_view.hidden=NO;assert(sv_attach());
    assert(!sv_has_line(1));
    score_mac_detach();assert(!sv_view && !sv_parent);
    /* Closed, opened again: a new window's view, an empty line cache. */
    assert(!strcmp(score_mac_window("{\"op\":\"close\"}"),"{\"open\":false}") && !score_window_view() && !swell_window);
    assert(!sv_attach());
    assert(strstr(score_mac_window(OPEN),"\"open\":true") && score_window_view()!=parent);
    assert(sv_attach() && sv_parent==score_window_view() && !sv_has_line(1));
    /* Destroyed by its host (REAPER closing it): gone. */
    swell_destroy((__bridge void *)swell_view);
    assert(!score_window_view() && !strcmp(score_mac_window("{\"op\":\"frame\"}"),"{\"open\":false}") && !sv_attach());
    puts("PASS the window opened, closed, destroyed by its host; AppKit attachment, backing size, editing passthrough, native drag/wheel, cache lifetime, hide and detach");
}
/* The core in the extension: every ScoreCore_* function registered as REAPER takes them (function,
   definition, vararg wrapper), callable, and text measured by CoreText as the Windows view does. */
static const char *reg_names[1024]; static void *reg_funcs[1024]; static int reg_n;   // (three names a core call: API_, APIdef_, APIvararg_)
static int fake_register(const char *name,void *p)
{
    assert(reg_n<1024); reg_names[reg_n]=strdup(name); reg_funcs[reg_n]=p; reg_n++; return 1;
}
static void *registered(const char *name)
{
    for(int i=0;i<reg_n;i++) if(!strcmp(reg_names[i],name)) return reg_funcs[i];
    return NULL;
}
static void core(void)
{
    score_window_register(fake_register,NULL,swell,NULL);
    score_mac_register(fake_register);
    int api=0,def=0,var=0;
    for(int i=0;i<reg_n;i++) {
        if(!strncmp(reg_names[i],"API_ScoreCore_",14)) api++;
        if(!strncmp(reg_names[i],"APIdef_ScoreCore_",17)) def++;
        if(!strncmp(reg_names[i],"APIvararg_ScoreCore_",20)) var++;
        assert(reg_funcs[i]);
    }
    assert(api>=30 && def==api && var==api);
    assert(registered("API_ScoreView_Attach") && registered("API_ScoreView_Window") && registered("API_ScoreCore_Run") && registered("API_ScoreCore_EditorFrame"));
    const char *(*to_json)(const char *)=registered("API_ScoreCore_ProfileToJson");
    const char *json=to_json("{\"name\":\"x\",\"rules\":[]}");
    assert(json && strstr(json,"\"x\""));
    double w=0,bold=0,wide=0,times=0;
    assert(score_mac_measure("Arial",20,false,false,"Hello",&w));
    assert(w>20 && w<80);                              /* (about 2.4 em of a 0.9 em font) */
    double hello=w;
    assert(score_mac_measure("Arial",20,true,false,"Hello",&bold) && bold>w);
    assert(score_mac_measure("Arial",40,false,false,"Hello",&wide) && fabs(wide-2*w)<0.01);
    assert(score_mac_measure("Times_New_Roman",20,false,true,"Hello",&times) && times>0 && times!=w);
    assert(score_mac_measure("Arial",20,false,false,"",&w) && w==0);
    assert(!score_mac_measure("No Such Font Anywhere",20,false,false,"Hello",&w));
    /* the music and the icons: the extension's own fonts, installed or not */
    const char *own[]={"Leland","Leland Text","lucide"};
    for(size_t i=0;i<3;i++) {
        size_t len=0; assert(score_mac_font(i,&len) && len>40000);
        CTFontDescriptorRef d=score_mac_descriptor([NSString stringWithUTF8String:own[i]]);
        assert(!CFBridgingRelease(CTFontDescriptorCopyAttribute(d,kCTFontURLAttribute)));   /* (no file: from memory) */
        CFRelease(d);
        CTFontRef f=sv_font(own[i],20,NO,NO,YES);
        assert([CFBridgingRelease(CTFontCopyFamilyName(f)) isEqualToString:[NSString stringWithUTF8String:own[i]]]);
    }
    assert(!score_mac_font(3,NULL));
    double one=0,pair=0;                               /* (a character beyond the BMP: one advance) */
    assert(score_mac_measure("Arial",20,false,false,"a",&one));
    assert(score_mac_measure("Arial",20,false,false,"a\xF0\x9F\x8E\xB5",&pair) && pair>one && pair<one+40);
    printf("PASS %d ScoreCore_* functions registered and callable; CoreText measurement (Arial \"Hello\" at 20 px: %.2f)\n",api,hello);
}
int main(int argc,const char **argv)
{
    @autoreleasepool {
        if(argc==2 && !strcmp(argv[1],"--host"))host();
        else if(argc==2 && !strcmp(argv[1],"--core"))core();
        else if(argc==2)fixture([NSString stringWithUTF8String:argv[1]]);
        else if(argc==3)dump([NSString stringWithUTF8String:argv[1]],[NSString stringWithUTF8String:argv[2]]);
        else return 2;
    }
    return 0;
}
