/* Export on macOS: the pages' drawing, as the core's list has it (export.rs), onto a PDF or PNG pages with
   CoreGraphics / CoreText. list_path, out_path, format ("pdf": one file of all the pages; "png": a file a page at
   dpi, out_path itself for one page, else out-1.png, out-2.png...) -> pages written (0: failed). */
#import "score_mac.h"
#import <ImageIO/ImageIO.h>
#include <string.h>

/* a font as REAPER's gfx makes it: `size` is its ascent plus descent (CoreText's size scaled so) */
static CTFontRef export_font(const char *face, double size, int bold, int italic)
{
    NSString *fam = [[NSString stringWithUTF8String:face] stringByReplacingOccurrencesOfString:@"_" withString:@" "];
    CTFontDescriptorRef d = score_mac_descriptor(fam);
    CTFontRef unit = CTFontCreateWithFontDescriptor(d, 100, NULL);
    double per = (CTFontGetAscent(unit) + CTFontGetDescent(unit)) / 100.0;
    CFRelease(unit);
    CTFontRef f = CTFontCreateWithFontDescriptor(d, per > 0 ? size / per : size, NULL);
    CFRelease(d);
    CTFontSymbolicTraits t = (bold ? kCTFontBoldTrait : 0) | (italic ? kCTFontItalicTrait : 0);
    if (t) {
        CTFontRef g = CTFontCreateCopyWithSymbolicTraits(f, 0, NULL, t, t);
        if (g) { CFRelease(f); f = g; }
    }
    return f;
}

static NSData *unhex(const char *h)
{
    NSMutableData *d = [NSMutableData data];
    for (size_t i = 0; h[i] && h[i + 1]; i += 2) {
        unsigned v; sscanf(h + i, "%2x", &v);
        unsigned char c = (unsigned char)v;
        [d appendBytes:&c length:1];
    }
    return d;
}

/* one page's lines (after its "P") onto ctx, y down from the page's top (the caller flips) */
static void export_draw(CGContextRef ctx, NSArray<NSString *> *lines, NSUInteger from, NSUInteger to)
{
    CGFloat r = 0, g = 0, b = 0, a = 1;
    int clips = 0;
    for (NSUInteger i = from; i < to; i++) {
        const char *ln = lines[i].UTF8String;
        char op = ln[0];
        if (op == 'C') {
            double cr, cg, cb, ca;
            if (sscanf(ln + 2, "%lf %lf %lf %lf", &cr, &cg, &cb, &ca) == 4) { r = cr; g = cg; b = cb; a = ca; }
            CGContextSetRGBFillColor(ctx, r, g, b, a);
            CGContextSetRGBStrokeColor(ctx, r, g, b, a);
        } else if (op == 'R') {
            double x, y, w, h;
            if (sscanf(ln + 2, "%lf %lf %lf %lf", &x, &y, &w, &h) == 4) CGContextFillRect(ctx, CGRectMake(x, y, w, h));
        } else if (op == 'L') {
            double x1, y1, x2, y2, w;
            if (sscanf(ln + 2, "%lf %lf %lf %lf %lf", &x1, &y1, &x2, &y2, &w) == 5) {
                CGContextSetLineWidth(ctx, w);
                CGContextBeginPath(ctx);
                CGContextMoveToPoint(ctx, x1, y1);
                CGContextAddLineToPoint(ctx, x2, y2);
                CGContextStrokePath(ctx);
            }
        } else if (op == 'G') {
            const char *p = ln + 2;
            char *end;
            long n = strtol(p, &end, 10);
            p = end;
            CGContextBeginPath(ctx);
            for (long k = 0; k < n; k++) {
                double x = strtod(p, &end); p = end;
                double y = strtod(p, &end); p = end;
                if (k == 0) CGContextMoveToPoint(ctx, x, y); else CGContextAddLineToPoint(ctx, x, y);
            }
            CGContextClosePath(ctx);
            CGContextFillPath(ctx);
        } else if (op == 'T') {
            char face[256], hexs[4096];
            double size, x, y;
            int bold, italic;
            if (sscanf(ln + 2, "%255s %lf %d %d %lf %lf %4095s", face, &size, &bold, &italic, &x, &y, hexs) == 7) {
                CTFontRef f = export_font(face, size, bold, italic);
                NSString *str = [[NSString alloc] initWithData:unhex(hexs) encoding:NSUTF8StringEncoding];
                CGColorRef col = CGColorCreateGenericRGB(r, g, b, a);
                NSAttributedString *as = [[NSAttributedString alloc] initWithString:str ? str : @"" attributes:@{
                    (__bridge id)kCTFontAttributeName: (__bridge id)f, (__bridge id)kCTForegroundColorAttributeName: (__bridge id)col }];
                CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)as);
                CGContextSaveGState(ctx);
                CGContextSetTextMatrix(ctx, CGAffineTransformMakeScale(1, -1));   /* (the page is flipped: y down) */
                CGContextSetTextPosition(ctx, x, y + CTFontGetAscent(f));          /* baseline: the cell's top + ascent */
                CTLineDraw(line, ctx);
                CGContextRestoreGState(ctx);
                CFRelease(line); CGColorRelease(col); CFRelease(f);
            }
        } else if (op == 'K') {
            double x, y, w, h;
            if (sscanf(ln + 2, "%lf %lf %lf %lf", &x, &y, &w, &h) == 4) {
                CGContextSaveGState(ctx);
                CGContextClipToRect(ctx, CGRectMake(x, y, w, h));
                clips++;
            }
        } else if (op == 'U' && clips > 0) {
            CGContextRestoreGState(ctx);
            clips--;
            CGContextSetRGBFillColor(ctx, r, g, b, a);
            CGContextSetRGBStrokeColor(ctx, r, g, b, a);
        }
    }
    while (clips-- > 0) CGContextRestoreGState(ctx);
}

int score_mac_export(const char *list_path, const char *out_path, const char *format, double dpi)
{
    @autoreleasepool {
        NSString *text = [NSString stringWithContentsOfFile:[NSString stringWithUTF8String:list_path]
                                                   encoding:NSUTF8StringEncoding error:nil];
        if (!text) return 0;
        NSArray<NSString *> *lines = [text componentsSeparatedByString:@"\n"];
        NSMutableArray<NSNumber *> *starts = [NSMutableArray array];
        for (NSUInteger i = 0; i < lines.count; i++) if ([lines[i] hasPrefix:@"P "]) [starts addObject:@(i)];
        if (starts.count == 0) return 0;
        BOOL pdf = strcmp(format, "png") != 0;
        NSString *out = [NSString stringWithUTF8String:out_path];
        CGContextRef doc = NULL;
        int pages = 0;
        for (NSUInteger p = 0; p < starts.count; p++) {
            NSUInteger from = starts[p].unsignedIntegerValue;
            NSUInteger to = p + 1 < starts.count ? starts[p + 1].unsignedIntegerValue : lines.count;
            double w = 595.28, h = 841.89;
            sscanf(lines[from].UTF8String + 2, "%lf %lf", &w, &h);
            if (pdf) {
                CGRect box = CGRectMake(0, 0, w, h);
                if (!doc) doc = CGPDFContextCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:out], &box, NULL);
                if (!doc) return 0;
                CGPDFContextBeginPage(doc, NULL);
                CGContextTranslateCTM(doc, 0, h);
                CGContextScaleCTM(doc, 1, -1);
                export_draw(doc, lines, from + 1, to);
                CGPDFContextEndPage(doc);
            } else {
                double k = (dpi > 0 ? dpi : 300) / 72.0;
                size_t pw = (size_t)ceil(w * k), ph = (size_t)ceil(h * k);
                CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
                CGContextRef bmp = CGBitmapContextCreate(NULL, pw, ph, 8, 0, cs, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
                CGColorSpaceRelease(cs);
                if (!bmp) return pages;
                CGContextSetRGBFillColor(bmp, 1, 1, 1, 1);
                CGContextFillRect(bmp, CGRectMake(0, 0, pw, ph));
                CGContextTranslateCTM(bmp, 0, ph);
                CGContextScaleCTM(bmp, k, -k);
                export_draw(bmp, lines, from + 1, to);
                CGImageRef img = CGBitmapContextCreateImage(bmp);
                NSString *file = starts.count == 1 ? out
                    : [NSString stringWithFormat:@"%@-%lu.png", [out stringByDeletingPathExtension], (unsigned long)(p + 1)];
                CGImageDestinationRef dst = CGImageDestinationCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:file],
                                                                            CFSTR("public.png"), 1, NULL);
                BOOL ok = NO;
                if (dst) {
                    double res = dpi > 0 ? dpi : 300;
                    CGImageDestinationAddImage(dst, img, (__bridge CFDictionaryRef)@{
                        (__bridge id)kCGImagePropertyDPIWidth: @(res), (__bridge id)kCGImagePropertyDPIHeight: @(res) });
                    ok = CGImageDestinationFinalize(dst);
                    CFRelease(dst);
                }
                CGImageRelease(img);
                CGContextRelease(bmp);
                if (!ok) return pages;
            }
            pages++;
        }
        if (doc) { CGPDFContextClose(doc); CGContextRelease(doc); }
        return pages;
    }
}
