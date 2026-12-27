/* The macOS video encoder (macos/score_mac/appkit/score_export.m's score_mac_video_*), on its own: two pages of
   drawing, three seconds of frames over them (video.rs's Film text, written here by hand), a tone for the sound.
   It checks the .mp4 written (4K, H.264, AAC, three seconds; a frame's page white, the cursor purple, what's around
   grey), and that a cancelled one leaves no file. Build and run on macOS:

     clang -fobjc-arc -O2 -Wall -Wextra -Werror -mmacosx-version-min=10.13 -framework Cocoa -framework CoreText \
       -framework ImageIO -framework AVFoundation -framework CoreMedia -framework CoreVideo \
       tests/video_mac.m macos/score_mac/appkit/score_export.m -o tests/out/video_mac && tests/out/video_mac tests/out
*/
#import "../macos/score_mac/appkit/score_mac.h"
#import <AVFoundation/AVFoundation.h>
#include <assert.h>
#include <math.h>
#include <unistd.h>

/* (the extension's fonts aren't here: the system's) */
CTFontDescriptorRef score_mac_descriptor(NSString *family)
{
    return CTFontDescriptorCreateWithNameAndSize((__bridge CFStringRef)family, 12);
}

static void save(NSString *path, NSString *text) { assert([text writeToFile:path atomically:YES encoding:NSUTF8StringEncoding error:nil]); }

/* a 16-bit stereo WAV at 48 kHz: a tone of `secs` */
static void tone(NSString *path, double secs)
{
    uint32_t n = (uint32_t)(secs * 48000), bytes = n * 4;
    NSMutableData *d = [NSMutableData data];
    uint32_t u32; uint16_t u16;
#define PUT(v, t) do { t = (v); [d appendBytes:&t length:sizeof t]; } while (0)
    [d appendBytes:"RIFF" length:4]; PUT(36 + bytes, u32); [d appendBytes:"WAVEfmt " length:8];
    PUT(16, u32); PUT(1, u16); PUT(2, u16); PUT(48000, u32); PUT(48000 * 4, u32); PUT(4, u16); PUT(16, u16);
    [d appendBytes:"data" length:4]; PUT(bytes, u32);
    for (uint32_t i = 0; i < n; i++) {
        int16_t v = (int16_t)(8000 * sin(2 * M_PI * 440 * i / 48000.0));
        [d appendBytes:&v length:2]; [d appendBytes:&v length:2];
    }
#undef PUT
    assert([d writeToFile:path atomically:YES]);
}

static double wait_for(void)
{
    double p;
    for (int i = 0; i < 6000 && (p = score_mac_video_progress()) >= 0 && p <= 1; i++) usleep(10000);
    return score_mac_video_progress();
}

/* a pixel of a frame of the video at t seconds (r, g, b out of 255) */
static void pixel(NSURL *url, double t, int x, int y, int rgb[3])
{
    AVAssetImageGenerator *g = [AVAssetImageGenerator assetImageGeneratorWithAsset:[AVURLAsset URLAssetWithURL:url options:nil]];
    g.requestedTimeToleranceBefore = kCMTimeZero; g.requestedTimeToleranceAfter = kCMTimeZero;
    CGImageRef img = [g copyCGImageAtTime:CMTimeMakeWithSeconds(t, 600) actualTime:NULL error:nil];
    assert(img && CGImageGetWidth(img) == 3840 && CGImageGetHeight(img) == 2160);
    uint8_t px[4] = { 0 };
    CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
    CGContextRef c = CGBitmapContextCreate(px, 1, 1, 8, 4, cs, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGContextDrawImage(c, CGRectMake(-x, -(2160 - 1 - y), 3840, 2160), img);   /* (y down: the image's row y) */
    CGContextRelease(c); CGColorSpaceRelease(cs); CGImageRelease(img);
    for (int i = 0; i < 3; i++) rgb[i] = px[i];
}

int main(int argc, char **argv)
{
    @autoreleasepool {
        NSString *dir = argc > 1 ? [NSString stringWithUTF8String:argv[1]] : NSTemporaryDirectory();
        [[NSFileManager defaultManager] createDirectoryAtPath:dir withIntermediateDirectories:YES attributes:nil error:nil];
        NSString *list = [dir stringByAppendingPathComponent:@"video.list"], *film = [dir stringByAppendingPathComponent:@"video.film"];
        NSString *wav = [dir stringByAppendingPathComponent:@"video.wav"], *mp4 = [dir stringByAppendingPathComponent:@"video.mp4"];
        /* two A4 pages (points): five black staff lines, a word */
        NSMutableString *l = [NSMutableString string];
        for (int p = 0; p < 2; p++) {
            [l appendString:@"P 595.276 841.890\nC 0 0 0 1\n"];
            for (int i = 0; i < 5; i++) [l appendFormat:@"R 34 %d 527 0.8\n", 100 + 6 * i];
            [l appendString:@"T Helvetica 20 0 0 34 60 4b79726965\n"];
        }
        save(list, l);
        /* page mode (scale: 2160 / 297 px a mm), 90 frames: page 1 then page 2, the cursor moving right */
        double k = 2160 / 297.0, dx = (3840 - 210 * k) / 2;
        NSMutableString *f = [NSMutableString stringWithFormat:@"V 3840 2160 30 90\nC 0.5686 0.5176 0.8510 0.9500 6\n"];
        for (int p = 1; p <= 2; p++) [f appendFormat:@"S %d %f %f 0 %f 0 %f 2160 0.3 0.31 0.34\n", p, k, dx, dx, 210 * k];
        for (int i = 0; i < 90; i++) [f appendFormat:@"F %d %f %f %f\n", i < 45 ? 0 : 1, dx + (20 + i) * k, 30 * k, 50 * k];
        save(film, f);
        tone(wav, 3.0);

        assert(score_mac_video_progress() == -3);
        assert(score_mac_video_start(list.UTF8String, film.UTF8String, wav.UTF8String, mp4.UTF8String) == 1);
        assert(score_mac_video_start(list.UTF8String, film.UTF8String, wav.UTF8String, mp4.UTF8String) == 0);   /* (one at a time) */
        double done = wait_for();
        if (done != 2) { fprintf(stderr, "not written: %g %s\n", done, score_mac_video_error()); return 1; }

        NSURL *url = [NSURL fileURLWithPath:mp4];
        AVURLAsset *a = [AVURLAsset URLAssetWithURL:url options:nil];
        AVAssetTrack *v = [a tracksWithMediaType:AVMediaTypeVideo].firstObject, *s = [a tracksWithMediaType:AVMediaTypeAudio].firstObject;
        assert(v && s);
        assert(fabs(v.nominalFrameRate - 30) < 0.01);
        assert(v.naturalSize.width == 3840 && v.naturalSize.height == 2160);
        FourCharCode vc = CMFormatDescriptionGetMediaSubType((__bridge CMFormatDescriptionRef)v.formatDescriptions.firstObject);
        FourCharCode ac = CMFormatDescriptionGetMediaSubType((__bridge CMFormatDescriptionRef)s.formatDescriptions.firstObject);
        assert(vc == kCMVideoCodecType_H264 && ac == kAudioFormatMPEG4AAC);
        double secs = CMTimeGetSeconds(a.duration);
        assert(fabs(secs - 3.0) < 0.05);
        int rgb[3];
        /* frame 30 (1 s): the cursor at 50 mm, across 30..50 mm down */
        pixel(url, 1.0, (int)(dx + 50 * k), (int)(40 * k), rgb);
        /* (purple: blue well over red and green; a thin line's colour paler for H.264's halved colour) */
        assert(rgb[2] > rgb[0] + 30 && rgb[2] > rgb[1] + 30 && rgb[0] < 200);
        pixel(url, 1.0, (int)(dx + 150 * k), (int)(200 * k), rgb);
        assert(rgb[0] > 240 && rgb[1] > 240 && rgb[2] > 240);    /* the page */
        pixel(url, 1.0, 40, 1000, rgb);
        assert(abs(rgb[0] - 77) < 12 && abs(rgb[2] - 87) < 12);  /* around it */
        pixel(url, 1.0, (int)(dx + 100 * k), (int)((100 + 12 + 0.4) * 25.4 / 72 * k + 0.5), rgb);
        assert(rgb[0] < 80);                                     /* a staff line */
        printf("written: %.2f s, %s\n", secs, mp4.UTF8String);

        /* cancelled: no file left */
        assert(score_mac_video_start(list.UTF8String, film.UTF8String, wav.UTF8String, mp4.UTF8String) == 1);
        score_mac_video_cancel();
        assert(wait_for() == -2);
        assert(![[NSFileManager defaultManager] fileExistsAtPath:mp4]);
        /* no sound: the picture alone */
        assert(score_mac_video_start(list.UTF8String, film.UTF8String, "", mp4.UTF8String) == 1);
        assert(wait_for() == 2);
        assert([[AVURLAsset URLAssetWithURL:url options:nil] tracksWithMediaType:AVMediaTypeAudio].count == 0);
        printf("ok\n");
    }
    return 0;
}
