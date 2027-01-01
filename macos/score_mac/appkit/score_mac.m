/* macOS page view. This backend is linked only by hosts/reaper/build_mac.sh. */
#import "score_mac.h"
#import <CoreText/CoreText.h>
#include <math.h>

/* A family's face: the extension's own (score_mac/src/fonts.rs) for the music, the icons and the score's text,
   that face of it (bold, italic) where it has one, else its regular; else the system's by that name. The caller
   releases it. */
CTFontDescriptorRef score_mac_face(NSString *family, BOOL bold, BOOL italic)
{
    static NSMutableDictionary *own;
    if (!own) {
        own = [NSMutableDictionary new];
        size_t len = 0;
        const uint8_t *bytes;
        for (size_t i = 0; (bytes = score_mac_font(i, &len)); i++) {
            NSData *data = [NSData dataWithBytesNoCopy:(void *)bytes length:len freeWhenDone:NO];
            CTFontDescriptorRef d = CTFontManagerCreateFontDescriptorFromData((__bridge CFDataRef)data);
            if (!d) continue;
            NSString *name = CFBridgingRelease(CTFontDescriptorCopyAttribute(d, kCTFontFamilyNameAttribute));
            NSDictionary *traits = CFBridgingRelease(CTFontDescriptorCopyAttribute(d, kCTFontTraitsAttribute));
            uint32_t t = [traits[(__bridge id)kCTFontSymbolicTrait] unsignedIntValue];
            NSString *key = [NSString stringWithFormat:@"%@|%d|%d", name.lowercaseString, (t & kCTFontBoldTrait) != 0, (t & kCTFontItalicTrait) != 0];
            if (name && !own[key]) own[key] = (__bridge id)d;
            CFRelease(d);
        }
    }
    NSString *low = family.lowercaseString;
    id d = family ? (own[[NSString stringWithFormat:@"%@|%d|%d", low, bold != NO, italic != NO]] ?: own[[NSString stringWithFormat:@"%@|0|0", low]]) : nil;
    if (d) return (CTFontDescriptorRef)CFBridgingRetain(d);
    return CTFontDescriptorCreateWithAttributes((__bridge CFDictionaryRef)@{
        (__bridge id)kCTFontFamilyNameAttribute: family ?: @"" });
}
/* ...its regular face */
CTFontDescriptorRef score_mac_descriptor(NSString *family) { return score_mac_face(family, NO, NO); }

/* A font's cell (ascent plus descent) and ascent, per point of its size, as a text's size and top are taken:
   CoreText's; the score's text font's (Edwin) its Windows ones, as the Windows and Linux views take them and
   REAPER's gfx does (its CoreText cell is 1 em, its Windows one 1.418: the same text otherwise drawn larger here) */
void score_mac_cell(CTFontRef f, double *cell, double *ascent)
{
    double size = CTFontGetSize(f);
    *ascent = CTFontGetAscent(f) / size;
    *cell = *ascent + CTFontGetDescent(f) / size;
    NSString *family = CFBridgingRelease(CTFontCopyFamilyName(f));
    if (![family isEqualToString:@"Edwin"]) return;
    NSData *os2 = CFBridgingRelease(CTFontCopyTable(f, kCTFontTableOS2, kCTFontTableOptionNoOptions));
    double upm = CTFontGetUnitsPerEm(f);
    if (os2.length < 78 || upm <= 0) return;
    const uint8_t *b = os2.bytes;
    double win_ascent = (b[74] << 8 | b[75]) / upm, win_descent = (b[76] << 8 | b[77]) / upm;
    *ascent = win_ascent;
    *cell = win_ascent + win_descent;
}

/* CTLine/CTFont objects are immutable. Cache parsed text, not a bitmap of music. */
static NSCache *sv_fonts, *sv_text;
static CTFontRef sv_font(const char *face, double size, BOOL bold, BOOL italic, BOOL em)
{
    if (!sv_fonts) { sv_fonts = [NSCache new]; sv_fonts.countLimit = 256; }
    NSString *family = [[NSString stringWithUTF8String:face] stringByReplacingOccurrencesOfString:@"_" withString:@" "];
    NSString *key = [NSString stringWithFormat:@"%@|%.9g|%d|%d|%d", family, size, bold, italic, em];
    id cached = [sv_fonts objectForKey:key];
    if (cached) return (__bridge CTFontRef)cached;
    CTFontDescriptorRef desc = score_mac_face(family, bold, italic);
    double px = size;
    if (!em) {
        CTFontRef unit = CTFontCreateWithFontDescriptor(desc, 100, NULL);
        double ratio, ascent;
        score_mac_cell(unit, &ratio, &ascent);
        CFRelease(unit);
        if (ratio > 0) px /= ratio;
    }
    CTFontRef font = CTFontCreateWithFontDescriptor(desc, px, NULL);
    CFRelease(desc);
    CTFontSymbolicTraits traits = (bold ? kCTFontBoldTrait : 0) | (italic ? kCTFontItalicTrait : 0);
    if (traits) {
        CTFontRef variant = CTFontCreateCopyWithSymbolicTraits(font, 0, NULL, traits, traits);
        if (variant) { CFRelease(font); font = variant; }
    }
    [sv_fonts setObject:CFBridgingRelease(font) forKey:key];
    return (__bridge CTFontRef)[sv_fonts objectForKey:key];
}

/* A text's width as the Windows view measures it for the core: the glyphs' advances (no kerning),
   the font sized as REAPER's gfx sizes it (ascent plus descent = px); false when the family isn't
   installed (CoreText would substitute one; DirectWrite's answer there is none). */
bool score_mac_measure(const char *face, double px, bool bold, bool italic, const char *text, double *width)
{
    if (!face || !text || !width || !(px > 0)) return false;
    @autoreleasepool {
        CTFontRef font = sv_font(face, px, bold, italic, NO);
        NSString *want = [[NSString stringWithUTF8String:face] stringByReplacingOccurrencesOfString:@"_" withString:@" "];
        NSString *got = CFBridgingRelease(CTFontCopyFamilyName(font));
        if (!want || !got || [want caseInsensitiveCompare:got] != NSOrderedSame) return false;
        NSString *string = [NSString stringWithUTF8String:text];
        if (!string) return false;
        CFIndex n = (CFIndex)string.length;
        if (n == 0) { *width = 0; return true; }
        UniChar *chars = malloc(sizeof(UniChar) * n);
        CGGlyph *glyphs = malloc(sizeof(CGGlyph) * n);
        CGSize *advances = malloc(sizeof(CGSize) * n);
        if (!chars || !glyphs || !advances) { free(chars); free(glyphs); free(advances); return false; }
        [string getCharacters:chars range:NSMakeRange(0, (NSUInteger)n)];
        CTFontGetGlyphsForCharacters(font, chars, glyphs, n);
        CTFontGetAdvancesForGlyphs(font, kCTFontOrientationHorizontal, glyphs, advances, n);
        double w = 0;
        for (CFIndex i = 0; i < n; i++)   /* (one advance per character: a surrogate pair's second half has none) */
            if (!(i > 0 && CFStringIsSurrogateLowCharacter(chars[i]) && CFStringIsSurrogateHighCharacter(chars[i-1])))
                w += advances[i].width;
        free(chars); free(glyphs); free(advances);
        *width = w;
        return true;
    }
}

static void sv_draw(void *context, const ScoreMacCommand *cmd)
{
    CGContextRef c = context;
    const double *v = cmd->v;
    switch (cmd->tag) {
        case 0:
            CGContextSetRGBFillColor(c, v[0], v[1], v[2], v[3]);
            CGContextSetRGBStrokeColor(c, v[0], v[1], v[2], v[3]);
            break;
        case 1: CGContextFillRect(c, CGRectMake(v[0], v[1], v[2], v[3])); break;
        case 2:
            CGContextSetLineWidth(c, v[4]);
            CGContextBeginPath(c); CGContextMoveToPoint(c, v[0], v[1]);
            CGContextAddLineToPoint(c, v[2], v[3]); CGContextStrokePath(c);
            break;
        case 3:
            CGContextBeginPath(c);
            for (size_t i = 0; i < cmd->count; i++) {
                double x = cmd->points[2*i], y = cmd->points[2*i+1];
                if (i == 0) CGContextMoveToPoint(c, x, y); else CGContextAddLineToPoint(c, x, y);
            }
            CGContextClosePath(c); CGContextFillPath(c); break;
        case 4: case 5: {
            if (!sv_text) { sv_text = [NSCache new]; sv_text.countLimit = 8192; }
            CTFontRef font = sv_font(cmd->face, v[0], v[1] != 0, v[2] != 0, cmd->tag == 5);
            NSString *string = [NSString stringWithUTF8String:cmd->text] ?: @"";
            NSString *key = [NSString stringWithFormat:@"%s|%.9g|%g|%g|%u|%@", cmd->face, v[0], v[1], v[2], cmd->tag, string];
            id cached = [sv_text objectForKey:key];
            if (!cached) {
                NSAttributedString *at = [[NSAttributedString alloc] initWithString:string attributes:@{
                    (__bridge id)kCTFontAttributeName: (__bridge id)font,
                    (__bridge id)kCTForegroundColorFromContextAttributeName: @YES }];
                cached = CFBridgingRelease(CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)at));
                [sv_text setObject:cached forKey:key];
            }
            CGContextSaveGState(c);
            CGContextSetTextMatrix(c, CGAffineTransformMakeScale(1, -1));
            double cell, ascent;
            score_mac_cell(font, &cell, &ascent);
            CGContextSetTextPosition(c, v[3], v[4] + (cmd->tag == 4 ? ascent * CTFontGetSize(font) : 0));
            CTLineDraw((__bridge CTLineRef)cached, c);
            CGContextRestoreGState(c); break;
        }
        case 6:
            CGContextSaveGState(c); CGContextClipToRect(c, CGRectMake(v[0], v[1], v[2], v[3])); break;
        case 7: case 101: CGContextRestoreGState(c); break;
        case 100:
            CGContextSaveGState(c); CGContextTranslateCTM(c, v[0], v[1]); CGContextScaleCTM(c, v[2], v[2]); break;
    }
}
void score_mac_render(ScoreMacState *s, CGContextRef c)
{
    CGContextSaveGState(c);
    CGContextSetShouldAntialias(c, true);
    CGContextSetShouldSmoothFonts(c, false);
    score_mac_draw(s, c, sv_draw);
    CGContextRestoreGState(c);
}

@interface ScoreMacView : NSView
@property(nonatomic, assign) ScoreMacState *score;
@end
@implementation ScoreMacView
- (BOOL)isFlipped { return YES; }
- (BOOL)isOpaque { return YES; }
/* The mouse and the keys are the window's (score_window.m), this only draws. */
- (NSView *)hitTest:(NSPoint)p { (void)p; return nil; }
- (BOOL)acceptsFirstResponder { return NO; }
- (void)drawRect:(NSRect)rect
{
    (void)rect;
    if (!self.score) return;
    NSSize pixels = [self convertSizeToBacking:self.bounds.size];
    if (pixels.width <= 0 || pixels.height <= 0) return;
    CGContextRef c = NSGraphicsContext.currentContext.CGContext;
    CGContextSaveGState(c);
    CGContextScaleCTM(c, self.bounds.size.width / pixels.width, self.bounds.size.height / pixels.height);
    score_mac_size(self.score, pixels.width, pixels.height);
    score_mac_render(self.score, c);
    CGContextRestoreGState(c);
}
- (void)viewDidChangeBackingProperties { [super viewDidChangeBackingProperties]; self.needsDisplay = YES; }
@end

static ScoreMacView *sv_view;
static __weak NSView *sv_parent;
static BOOL sv_panning;
static NSInteger sv_pan_button = -1;
static NSPoint sv_last;
static NSRect sv_rect;

void score_mac_detach(void)
{
    sv_panning = NO;
    [sv_view removeFromSuperview];
    if (sv_view.score) score_mac_free(sv_view.score);
    sv_view.score = NULL; sv_view = nil; sv_parent = nil;
    sv_rect = NSZeroRect;
    [sv_text removeAllObjects]; [sv_fonts removeAllObjects];
}
/* put in the editor's window (score_window.m), again when that was made anew: docked or floated */
static bool sv_attach(void)
{
    if (![NSThread isMainThread]) return false;
    NSView *parent = score_window_view();
    if (!parent.window || parent.hiddenOrHasHiddenAncestor) { score_mac_detach(); return false; }
    if (parent == sv_parent) return true;
    ScoreMacState *score = sv_view.score; NSRect rect = sv_rect;   /* (what it shows kept) */
    sv_view.score = NULL;
    score_mac_detach(); sv_parent = parent; sv_rect = rect;
    sv_view = [[ScoreMacView alloc] initWithFrame:parent.bounds];   /* (all of the window, the score in its place) */
    sv_view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    sv_view.score = score ? score : score_mac_new();
    sv_view.wantsLayer = YES;
    [parent addSubview:sv_view positioned:NSWindowAbove relativeTo:nil];
    return true;
}
static void sv_set_rect(int x, int y, int w, int h)
{
    if (!sv_view) return;
    sv_rect = NSMakeRect(x,y,w,h);
    if (w <= 0 || h <= 0) sv_panning = NO;
    score_mac_place(sv_view.score,x,y,w,h);
    sv_view.needsDisplay = YES;
}
static void sv_scene(const char *s) { if (sv_view.score) { score_mac_scene(sv_view.score,s); sv_view.needsDisplay=YES; } }
static void sv_line(int id,const char *s) { if (sv_view.score) { score_mac_line(sv_view.score,id,s); sv_view.needsDisplay=YES; } }
static bool sv_has_line(int id) { return sv_view.score && score_mac_has_line(sv_view.score,id); }
static void sv_overlay(const char *s) { if (sv_view.score) { score_mac_overlay(sv_view.score,s); sv_view.needsDisplay=YES; } }
static void sv_set_view(double x,double y,double sp) { if (sv_view.score) { score_mac_set_view(sv_view.score,x,y,sp); sv_view.needsDisplay=YES; } }
static void sv_get_view(double *x,double *y,double *sp,int *changed)
{
    double v[3]={0}; bool ch = sv_view.score && score_mac_get_view(sv_view.score,v);
    if(x)*x=v[0]; if(y)*y=v[1]; if(sp)*sp=v[2]; if(changed)*changed=ch;
}
static bool sv_ready(void) { return sv_view.score != NULL; }
static void sv_core_line(int id, const char *s) { sv_line(id, s); }
static bool sv_is_panning(void)
{
    if (sv_panning && (!NSApp.active || !sv_parent.window.keyWindow ||
        !(NSEvent.pressedMouseButtons & (1UL << sv_pan_button)))) sv_panning=NO;
    return sv_panning;
}

/* Locked (a modal over the score: a video being exported): its scrolling, zooming and panning ignored, not passed on */
static BOOL sv_locked;
static void sv_set_locked(bool on) { sv_locked = on; if (on) sv_panning = NO; }
static BOOL sv_navigation(NSEvent *e)
{
    switch (e.type) {
    case NSEventTypeMagnify: case NSEventTypeScrollWheel: return YES;
    case NSEventTypeOtherMouseDown: case NSEventTypeOtherMouseDragged: case NSEventTypeOtherMouseUp: return e.buttonNumber == 2;
    case NSEventTypeLeftMouseDown: case NSEventTypeLeftMouseDragged: return (e.modifierFlags & NSEventModifierFlagOption) != 0;
    default: return NO;
    }
}

static BOOL sv_navigate_event(NSEvent *e, NSPoint p)
{
    if (sv_locked) return sv_navigation(e);
    /* (the wheel and a pinch are the window's (score_window.m), passed to the core: only a pan drag is this view's) */
    if ((e.type == NSEventTypeOtherMouseDown && e.buttonNumber == 2) ||
               (e.type == NSEventTypeLeftMouseDown && (e.modifierFlags & NSEventModifierFlagOption))) {
        sv_panning=YES; sv_pan_button=e.buttonNumber; sv_last=p;
    } else if (sv_panning && e.buttonNumber == sv_pan_button &&
               (e.type == NSEventTypeOtherMouseDragged || e.type == NSEventTypeLeftMouseDragged)) {
        score_mac_navigate(sv_view.score,2,sv_last.x-p.x,sv_last.y-p.y,p.x,p.y,false,false); sv_last=p;
    } else if (sv_panning && e.buttonNumber == sv_pan_button &&
               (e.type == NSEventTypeOtherMouseUp || e.type == NSEventTypeLeftMouseUp)) {
        sv_panning=NO;
    } else return NO;
    sv_view.needsDisplay=YES;
    [sv_view displayIfNeeded];
    return YES;
}

BOOL score_mac_event(NSEvent *e)
{
    if (!sv_view || !sv_parent.window || sv_parent.hiddenOrHasHiddenAncestor) {
        sv_panning=NO; return NO;
    }
    if (!NSApp.active || !sv_parent.window.keyWindow) { sv_panning=NO; return NO; }
    NSPoint screen = e.window ? [e.window convertPointToScreen:e.locationInWindow] : NSEvent.mouseLocation;
    NSPoint p = [sv_view convertPoint:[sv_view.window convertPointFromScreen:screen] fromView:nil];
    /* (in pixels, from the top: convertPointToBacking would give a flipped view's y upside down, below 0) */
    CGFloat k = sv_view.window.backingScaleFactor;
    p.x *= k; p.y *= k;
    p.x -= sv_rect.origin.x; p.y -= sv_rect.origin.y;   /* (from the score's corner) */
    BOOL inside = NSPointInRect(p, NSMakeRect(0,0,sv_rect.size.width,sv_rect.size.height));
    NSInteger top = [NSWindow windowNumberAtPoint:screen belowWindowWithWindowNumber:0];
    if (!sv_panning && (!inside || top != sv_view.window.windowNumber)) return NO;
    return sv_navigate_event(e,p);
}

/* REAPER's vararg ABI stores integers in slots and doubles through pointers. */
static int sv_int(void *p) { return (int)(intptr_t)p; }
static double sv_double(void *p) { return p ? *(double *)p : 0; }
static void *sv_attach_v(void **a,int n) { (void)a;(void)n;return (void *)(intptr_t)sv_attach(); }
static void *sv_detach_v(void **a,int n) { (void)a;(void)n;score_mac_detach();return NULL; }
static void *sv_rect_v(void **a,int n) { if(n>=4)sv_set_rect(sv_int(a[0]),sv_int(a[1]),sv_int(a[2]),sv_int(a[3]));return NULL; }
static void *sv_scene_v(void **a,int n) { if(n>=1)sv_scene(a[0]);return NULL; }
static void *sv_line_v(void **a,int n) { if(n>=2)sv_line(sv_int(a[0]),a[1]);return NULL; }
static void *sv_has_v(void **a,int n) { return (void *)(intptr_t)(n>=1 && sv_has_line(sv_int(a[0]))); }
static void *sv_overlay_v(void **a,int n) { if(n>=1)sv_overlay(a[0]);return NULL; }
static void *sv_set_v(void **a,int n) { if(n>=3)sv_set_view(sv_double(a[0]),sv_double(a[1]),sv_double(a[2]));return NULL; }
static void *sv_get_v(void **a,int n) { if(n>=4)sv_get_view(a[0],a[1],a[2],a[3]);return NULL; }
static void *sv_panning_v(void **a,int n) { (void)a;(void)n;return (void *)(intptr_t)sv_is_panning(); }
static void *sv_locked_v(void **a,int n) { if(n>=1)sv_set_locked((bool)(intptr_t)a[0]);return NULL; }

void score_mac_register(int (*reg)(const char *,void *))
{
#define API(name,fn,wrapper,def) reg("API_" name,(void *)fn); reg("APIvararg_" name,(void *)wrapper); reg("APIdef_" name,(void *)def)
    API("ScoreView_Attach",sv_attach,sv_attach_v,"bool\0\0\0Put the page view in the Score Editor's window. Whether it's there.\0");
    API("ScoreView_Detach",score_mac_detach,sv_detach_v,"void\0\0\0Detach the native page view.\0");
    API("ScoreView_SetRect",sv_set_rect,sv_rect_v,"void\0int,int,int,int\0x,y,w,h\0The score's place in the window, in backing pixels; zero: no score.\0");
    API("ScoreView_SetScene",sv_scene,sv_scene_v,"void\0const char*\0scene\0Pages and placed music systems.\0");
    API("ScoreView_SetLine",sv_line,sv_line_v,"void\0int,const char*\0id,ops\0Cache a music system.\0");
    API("ScoreView_HasLine",sv_has_line,sv_has_v,"bool\0int\0id\0Whether a system is cached.\0");
    API("ScoreView_SetOverlay",sv_overlay,sv_overlay_v,"void\0const char*\0ops\0What's drawn over the score: on its pages, then in the window's pixels.\0");
    API("ScoreView_SetView",sv_set_view,sv_set_v,"void\0double,double,double\0scroll_x,scroll_y,sp\0Set native scroll and zoom.\0");
    API("ScoreView_GetView",sv_get_view,sv_get_v,"void\0double*,double*,double*,int*\0scroll_xOut,scroll_yOut,spOut,changedOut\0Read native scroll and zoom.\0");
    API("ScoreView_Panning",sv_is_panning,sv_panning_v,"bool\0\0\0Whether native navigation is being dragged.\0");
    API("ScoreView_SetLocked",sv_set_locked,sv_locked_v,"void\0bool\0on\0Locked: the page view's scrolling, zooming and panning ignored.\0");
#undef API
    /* the core, its lines sent to this view (score_view's DLL does the same on Windows) */
    const ScoreMacCoreHooks hooks = { score_mac_measure, sv_ready, sv_has_line, sv_core_line, score_window_hooks() };
    score_mac_register_core(reg, &hooks);
}
