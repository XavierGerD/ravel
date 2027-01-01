/* Export on macOS: the pages' drawing, as the core's list has it (export.rs), onto a PDF or PNG pages with
   CoreGraphics / CoreText. list_path, out_path, format ("pdf": one file of all the pages; "png": a file a page at
   dpi, out_path itself for one page, else out-1.png, out-2.png...) -> pages written (0: failed). */
#import "score_mac.h"
#import <ImageIO/ImageIO.h>
#import <AVFoundation/AVFoundation.h>
#include <stdatomic.h>
#include <string.h>

/* a font as REAPER's gfx makes it: `size` is its ascent plus descent (CoreText's size scaled so) */
static CTFontRef export_font(const char *face, double size, int bold, int italic)
{
    NSString *fam = [[NSString stringWithUTF8String:face] stringByReplacingOccurrencesOfString:@"_" withString:@" "];
    CTFontDescriptorRef d = score_mac_face(fam, bold != 0, italic != 0);
    CTFontRef unit = CTFontCreateWithFontDescriptor(d, 100, NULL);
    double per, ascent;
    score_mac_cell(unit, &per, &ascent);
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
                double cell, ascent;
                score_mac_cell(f, &cell, &ascent);
                CGContextSetTextPosition(ctx, x, y + ascent * CTFontGetSize(f));   /* baseline: the cell's top + ascent */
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

/* ---- video (score_mac_video_*): a 4K picture a frame, each its shot's page with the cursor over it ---- */

typedef struct { int page; double scale, dx, dy, cx, cy, cw, ch, r, g, b; } VideoShot;
typedef struct { int shot; int cursor; float x, y1, y2; } VideoFrame;

static atomic_int video_done;          /* frames written */
static atomic_int video_state = -3;    /* 0 running, 2 written, -1 failed, -2 cancelled, -3 none */
static atomic_bool video_stop;
static _Atomic bool video_cancelled;   /* (stopped by the user, not by a failure) */
static int video_total;
static char video_why[512];            /* (why it failed, as the system says) */
static void video_failed(NSString *why) { snprintf(video_why, sizeof video_why, "%s", why.UTF8String ? why.UTF8String : "failed"); }

/* a shot's picture, BGRA, y down: what's around, white within the clip, the page drawn there */
static uint8_t *video_shot(NSArray<NSString *> *lines, NSArray<NSNumber *> *starts, VideoShot s, int w, int h, size_t row)
{
    uint8_t *px = calloc(row * h, 1);
    if (!px) return NULL;
    CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
    CGContextRef c = CGBitmapContextCreate(px, w, h, 8, row, cs, kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Little);
    CGColorSpaceRelease(cs);
    if (!c) { free(px); return NULL; }
    CGContextTranslateCTM(c, 0, h);
    CGContextScaleCTM(c, 1, -1);
    CGContextSetRGBFillColor(c, s.r, s.g, s.b, 1);
    CGContextFillRect(c, CGRectMake(0, 0, w, h));
    CGRect clip = CGRectMake(s.cx, s.cy, s.cw, s.ch);
    CGContextSetRGBFillColor(c, 1, 1, 1, 1);
    CGContextFillRect(c, clip);
    NSUInteger p = (NSUInteger)(s.page - 1);
    if (p < starts.count) {
        NSUInteger from = starts[p].unsignedIntegerValue + 1;
        NSUInteger to = p + 1 < starts.count ? starts[p + 1].unsignedIntegerValue : lines.count;
        CGContextClipToRect(c, clip);
        CGContextTranslateCTM(c, s.dx, s.dy);
        CGContextScaleCTM(c, s.scale * 25.4 / 72, s.scale * 25.4 / 72);   /* (the list's points, the shot's mm) */
        export_draw(c, lines, from, to);
    }
    CGContextRelease(c);
    return px;
}

int score_mac_video_start(const char *list_path, const char *frames_path, const char *wav_path, const char *out_path)
{
    if (atomic_load(&video_state) == 0) return 0;
    @autoreleasepool {
        NSString *list = [NSString stringWithContentsOfFile:[NSString stringWithUTF8String:list_path] encoding:NSUTF8StringEncoding error:nil];
        NSString *film = [NSString stringWithContentsOfFile:[NSString stringWithUTF8String:frames_path] encoding:NSUTF8StringEncoding error:nil];
        if (!list || !film) return 0;
        NSArray<NSString *> *lines = [list componentsSeparatedByString:@"\n"];
        NSMutableArray<NSNumber *> *starts = [NSMutableArray array];
        for (NSUInteger i = 0; i < lines.count; i++) if ([lines[i] hasPrefix:@"P "]) [starts addObject:@(i)];
        int w = 0, h = 0, fps = 0, n = 0;
        double cr = 0.57, cg = 0.52, cb = 0.85, ca = 0.95, cpx = 6;
        NSMutableData *shots = [NSMutableData data], *frames = [NSMutableData data];
        for (NSString *l in [film componentsSeparatedByString:@"\n"]) {
            const char *t = l.UTF8String;
            if (t[0] == 'V') sscanf(t + 2, "%d %d %d %d", &w, &h, &fps, &n);
            else if (t[0] == 'C') sscanf(t + 2, "%lf %lf %lf %lf %lf", &cr, &cg, &cb, &ca, &cpx);
            else if (t[0] == 'S') {
                VideoShot s;
                if (sscanf(t + 2, "%d %lf %lf %lf %lf %lf %lf %lf %lf %lf %lf", &s.page, &s.scale, &s.dx, &s.dy, &s.cx, &s.cy, &s.cw, &s.ch,
                           &s.r, &s.g, &s.b) == 11) [shots appendBytes:&s length:sizeof s];
            } else if (t[0] == 'F') {
                VideoFrame f = { 0, 0, 0, 0, 0 };
                int got = sscanf(t + 2, "%d %f %f %f", &f.shot, &f.x, &f.y1, &f.y2);
                f.cursor = got == 4;
                if (got >= 1) [frames appendBytes:&f length:sizeof f];
            }
        }
        NSUInteger nshots = shots.length / sizeof(VideoShot), nframes = frames.length / sizeof(VideoFrame);
        if (w <= 0 || h <= 0 || fps <= 0 || nframes == 0 || nshots == 0 || starts.count == 0) return 0;
        for (NSUInteger k = 0; k < nframes; k++) if ((NSUInteger)((const VideoFrame *)frames.bytes)[k].shot >= nshots) return 0;

        NSURL *out = [NSURL fileURLWithPath:[NSString stringWithUTF8String:out_path]];
        [[NSFileManager defaultManager] removeItemAtURL:out error:nil];
        NSError *err = nil;
        AVAssetWriter *writer = [AVAssetWriter assetWriterWithURL:out fileType:AVFileTypeMPEG4 error:&err];
        if (!writer) return 0;
        /* (YouTube's recommended for 4K at 30: H.264 High, about 40 Mbit/s, a key frame every second) */
        AVAssetWriterInput *vin = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:@{
            AVVideoCodecKey: AVVideoCodecTypeH264, AVVideoWidthKey: @(w), AVVideoHeightKey: @(h),
            AVVideoCompressionPropertiesKey: @{ AVVideoAverageBitRateKey: @(40000000), AVVideoProfileLevelKey: AVVideoProfileLevelH264HighAutoLevel,
                                                AVVideoMaxKeyFrameIntervalKey: @(fps), AVVideoExpectedSourceFrameRateKey: @(fps),
                                                AVVideoAllowFrameReorderingKey: @YES } }];
        vin.expectsMediaDataInRealTime = NO;
        AVAssetWriterInputPixelBufferAdaptor *adaptor = [AVAssetWriterInputPixelBufferAdaptor assetWriterInputPixelBufferAdaptorWithAssetWriterInput:vin
            sourcePixelBufferAttributes:@{ (__bridge id)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA),
                                           (__bridge id)kCVPixelBufferWidthKey: @(w), (__bridge id)kCVPixelBufferHeightKey: @(h) }];
        if (![writer canAddInput:vin]) return 0;
        [writer addInput:vin];
        /* the sound: the WAV read as 16-bit PCM, written as AAC */
        AVAssetReader *reader = nil;
        AVAssetReaderTrackOutput *aout = nil;
        AVAssetWriterInput *ain = nil;
        if (wav_path && wav_path[0]) {
            AVURLAsset *wav = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:[NSString stringWithUTF8String:wav_path]] options:nil];
            AVAssetTrack *track = [wav tracksWithMediaType:AVMediaTypeAudio].firstObject;
            reader = track ? [AVAssetReader assetReaderWithAsset:wav error:&err] : nil;
            if (!reader) return 0;
            aout = [AVAssetReaderTrackOutput assetReaderTrackOutputWithTrack:track outputSettings:@{
                AVFormatIDKey: @(kAudioFormatLinearPCM), AVSampleRateKey: @48000, AVNumberOfChannelsKey: @2, AVLinearPCMBitDepthKey: @16,
                AVLinearPCMIsFloatKey: @NO, AVLinearPCMIsBigEndianKey: @NO, AVLinearPCMIsNonInterleaved: @NO }];
            [reader addOutput:aout];
            AudioChannelLayout stereo = { .mChannelLayoutTag = kAudioChannelLayoutTag_Stereo };
            ain = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeAudio outputSettings:@{
                AVFormatIDKey: @(kAudioFormatMPEG4AAC), AVSampleRateKey: @48000, AVNumberOfChannelsKey: @2, AVEncoderBitRateKey: @320000,
                AVChannelLayoutKey: [NSData dataWithBytes:&stereo length:sizeof stereo] }];
            ain.expectsMediaDataInRealTime = NO;
            if (![writer canAddInput:ain]) return 0;
            [writer addInput:ain];
            if (![reader startReading]) return 0;
        }
        if (![writer startWriting]) { [reader cancelReading]; return 0; }
        [writer startSessionAtSourceTime:kCMTimeZero];

        video_why[0] = 0;
        video_total = (int)nframes;
        atomic_store(&video_done, 0);
        atomic_store(&video_stop, false);
        atomic_store(&video_cancelled, false);
        atomic_store(&video_state, 0);
        CMTime end = CMTimeMake((int64_t)nframes, fps);
        dispatch_group_t group = dispatch_group_create();
        dispatch_queue_t vq = dispatch_queue_create("ravel.video.frames", DISPATCH_QUEUE_SERIAL);
        dispatch_queue_t aq = dispatch_queue_create("ravel.video.sound", DISPATCH_QUEUE_SERIAL);
        dispatch_group_enter(group);
        __block NSUInteger k = 0;
        __block int held = -1;
        __block uint8_t *shot_px = NULL;
        /* (each input finished once: AVFoundation may call its block again after, which mustn't leave the group twice) */
        __block BOOL vdone = NO, adone = NO;
        size_t row = (size_t)w * 4;
        /* the frames' buffers: a pool of our own, kept until the last frame (the adaptor's can be replaced, and freed,
           while the encoder works) */
        __block CVPixelBufferPoolRef pool = NULL;
        CVPixelBufferPoolCreate(NULL, NULL, (__bridge CFDictionaryRef)@{
            (__bridge id)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA), (__bridge id)kCVPixelBufferWidthKey: @(w),
            (__bridge id)kCVPixelBufferHeightKey: @(h), (__bridge id)kCVPixelBufferIOSurfacePropertiesKey: @{} }, &pool);
        if (!pool) { [writer cancelWriting]; [reader cancelReading]; atomic_store(&video_state, -1); video_failed(@"no frame buffers"); return 0; }
        [vin requestMediaDataWhenReadyOnQueue:vq usingBlock:^{
            while (!vdone && vin.readyForMoreMediaData) {
                if (atomic_load(&video_stop) || k >= nframes) {
                    vdone = YES;
                    [vin markAsFinished];
                    free(shot_px); shot_px = NULL;
                    CVPixelBufferPoolRelease(pool); pool = NULL;
                    dispatch_group_leave(group);
                    return;
                }
                @autoreleasepool {
                    VideoFrame f = ((const VideoFrame *)frames.bytes)[k];
                    VideoShot s = ((const VideoShot *)shots.bytes)[f.shot];
                    if (held != f.shot) {
                        free(shot_px);
                        shot_px = video_shot(lines, starts, s, w, h, row);
                        held = f.shot;
                    }
                    CVPixelBufferRef buf = NULL;
                    if (!shot_px || CVPixelBufferPoolCreatePixelBuffer(NULL, pool, &buf) != kCVReturnSuccess) {
                        atomic_store(&video_stop, true);
                        continue;
                    }
                    CVPixelBufferLockBaseAddress(buf, 0);
                    uint8_t *base = CVPixelBufferGetBaseAddress(buf);
                    size_t brow = CVPixelBufferGetBytesPerRow(buf);
                    for (int y = 0; y < h; y++) memcpy(base + brow * y, shot_px + row * y, row);
                    if (f.cursor) {
                        CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
                        CGContextRef c = CGBitmapContextCreate(base, w, h, 8, brow, cs, kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Little);
                        CGColorSpaceRelease(cs);
                        if (c) {
                            double cw = fmax(1.0, cpx);
                            CGContextTranslateCTM(c, 0, h);
                            CGContextScaleCTM(c, 1, -1);
                            CGContextSetRGBFillColor(c, cr, cg, cb, ca);
                            CGContextFillRect(c, CGRectMake(f.x - cw / 2, f.y1, cw, f.y2 - f.y1));
                            CGContextRelease(c);
                        }
                    }
                    CVPixelBufferUnlockBaseAddress(buf, 0);
                    BOOL ok = [adaptor appendPixelBuffer:buf withPresentationTime:CMTimeMake((int64_t)k, fps)];
                    CVPixelBufferRelease(buf);
                    if (!ok) { atomic_store(&video_stop, true); continue; }
                    k++;
                    atomic_store(&video_done, (int)k);
                }
            }
        }];
        if (ain) {
            dispatch_group_enter(group);
            [ain requestMediaDataWhenReadyOnQueue:aq usingBlock:^{
                while (!adone && ain.readyForMoreMediaData) {
                    CMSampleBufferRef sb = atomic_load(&video_stop) ? NULL : [aout copyNextSampleBuffer];
                    /* (the sound past the picture's end left out) */
                    if (sb && CMTimeCompare(CMSampleBufferGetPresentationTimeStamp(sb), end) >= 0) { CFRelease(sb); sb = NULL; }
                    if (!sb) {
                        adone = YES;
                        [ain markAsFinished];
                        [reader cancelReading];
                        dispatch_group_leave(group);
                        return;
                    }
                    BOOL ok = [ain appendSampleBuffer:sb];
                    CFRelease(sb);
                    if (!ok) atomic_store(&video_stop, true);
                }
            }];
        }
        dispatch_group_notify(group, dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            BOOL whole = k >= nframes && !atomic_load(&video_stop);
            if (!whole) {
                if (!atomic_load(&video_cancelled))
                    video_failed(writer.error ? writer.error.localizedDescription : reader.error ? reader.error.localizedDescription : @"a frame couldn't be drawn");
                [writer cancelWriting];
                [[NSFileManager defaultManager] removeItemAtURL:out error:nil];
                atomic_store(&video_state, atomic_load(&video_cancelled) ? -2 : -1);
                return;
            }
            [writer endSessionAtSourceTime:end];
            [writer finishWritingWithCompletionHandler:^{
                BOOL ok = writer.status == AVAssetWriterStatusCompleted;
                if (!ok) { video_failed(writer.error.localizedDescription); [[NSFileManager defaultManager] removeItemAtURL:out error:nil]; }
                atomic_store(&video_state, ok ? 2 : -1);
            }];
        });
        return 1;
    }
}

double score_mac_video_progress(void)
{
    int st = atomic_load(&video_state);
    if (st != 0) return st;
    return video_total > 0 ? fmin(1.0, (double)atomic_load(&video_done) / video_total) : 0;
}

void score_mac_video_cancel(void)
{
    if (atomic_load(&video_state) != 0) return;
    atomic_store(&video_cancelled, true);
    atomic_store(&video_stop, true);
}

const char *score_mac_video_error(void) { return video_why; }
