/* The app's sound. Each track plays through an instrument of its own: macOS's General MIDI synthesizer (the DLS one,
   which needs no file), chosen by the program changes in its MIDI, or by its name; or all of them go to a MIDI port, on
   the channels their notes have. Rust hands the messages over a little ahead (`ravel_send`). A MIDI keyboard's go to the
   editor (`ravel_played`). */
#import <AVFoundation/AVFoundation.h>
#import <AudioToolbox/AudioToolbox.h>
#import <CoreMIDI/CoreMIDI.h>
#import <mach/mach_time.h>
#import "ravel_sound.h"

int ravel_instrument(size_t track);                             /* hosts/app/src/lib.rs's */
void ravel_played(const unsigned char *msg, size_t n, double ago);

static NSString *const kOwn = @"Ravel’s own sounds", *const kPort = @"Ravel’s MIDI port (for other apps)", *const kSetting = @"MIDI output";
enum { DRUMS = 128, DRUM_CHANNEL = 9 };

static BOOL g_offline;
static NSString *g_output;                                      /* as picked: it may not be there now */
static AVAudioEngine *g_engine;
static MIDIClientRef g_client;
static MIDIPortRef g_in, g_out;
static MIDIEndpointRef g_source;                                /* the app's own port */
static NSMutableSet<NSNumber *> *g_listened;                    /* the keyboards' ports listened to */

static double ticks_a_second(void)
{
    static double k;
    if (!k) { mach_timebase_info_data_t t; mach_timebase_info(&t); k = 1e9 * t.denom / t.numer; }
    return k;
}

/* ---- the app's own sounds ---- */

/* a track's instrument. program: what it's set to; own: its MIDI said so, not its name */
@interface RavelVoice : NSObject { @public AVAudioUnitMIDIInstrument *unit; int program; BOOL own; } @end
@implementation RavelVoice @end
static NSMutableDictionary<NSNumber *, RavelVoice *> *g_voices;

/* a message kept until its time */
typedef struct { uint64_t at; uint64_t order; AudioUnit unit; unsigned char msg[3]; } Due;
/* (on g_queue alone) */
static dispatch_queue_t g_queue;
static dispatch_source_t g_timer;
static NSMutableData *g_due;                                    /* Dues, in order */
static uint64_t g_order;

static void send_due(void)
{
    uint64_t now = mach_absolute_time();
    NSUInteger n = g_due.length / sizeof(Due), k = 0;
    const Due *d = g_due.bytes;
    for (; k < n && d[k].at <= now; k++) MusicDeviceMIDIEvent(d[k].unit, d[k].msg[0], d[k].msg[1], d[k].msg[2], 0);
    [g_due replaceBytesInRange:NSMakeRange(0, k * sizeof(Due)) withBytes:NULL length:0];
    if (!g_due.length) { dispatch_source_set_timer(g_timer, DISPATCH_TIME_FOREVER, DISPATCH_TIME_FOREVER, 0); return; }
    double wait = (((const Due *)g_due.bytes)->at - now) / ticks_a_second();
    dispatch_source_set_timer(g_timer, dispatch_time(DISPATCH_TIME_NOW, (int64_t)(wait * 1e9)), DISPATCH_TIME_FOREVER, 0);
}
static void send_at(AudioUnit unit, const unsigned char *msg, size_t n, uint64_t at)
{
    Due x = { at, 0, unit, { msg[0], n > 1 ? msg[1] : 0, n > 2 ? msg[2] : 0 } };
    if (g_offline) { MusicDeviceMIDIEvent(unit, x.msg[0], x.msg[1], x.msg[2], 0); return; }
    dispatch_async(g_queue, ^{
        Due y = x;
        y.order = g_order++;
        NSUInteger k = g_due.length / sizeof(Due);
        const Due *d = g_due.bytes;
        while (k > 0 && d[k - 1].at > y.at) k--;               /* (at one time: as they came) */
        [g_due replaceBytesInRange:NSMakeRange(k * sizeof(Due), 0) withBytes:&y length:sizeof y];
        send_due();
    });
}
static BOOL engine_on(void)
{
    if (!g_engine) {
        g_engine = [AVAudioEngine new];
        g_voices = [NSMutableDictionary dictionary];
        if (g_offline) {
            AVAudioFormat *f = [[AVAudioFormat alloc] initStandardFormatWithSampleRate:44100 channels:2];
            [g_engine enableManualRenderingMode:AVAudioEngineManualRenderingModeOffline format:f maximumFrameCount:4096 error:NULL];
        }
        g_engine.mainMixerNode.outputVolume = 0.8;
    }
    if (g_engine.running) return YES;
    NSError *e = nil;
    if (g_voices.count && ![g_engine startAndReturnError:&e]) {
        static BOOL said;
        if (!said) NSLog(@"Ravel: no sound: %@", e.localizedDescription);
        said = YES;
        return NO;
    }
    return YES;                                                 /* (with no instrument yet, it starts at the first) */
}
static void set_program(RavelVoice *v, int program, uint64_t at)
{
    v->program = program;
    if (program == DRUMS) return;
    /* (voice 2 is on a channel of its own: the same instrument) */
    for (int c = 0; c < 16; c++) if (c != DRUM_CHANNEL) send_at(v->unit.audioUnit, (unsigned char[]){ (unsigned char)(0xC0 | c), (unsigned char)program }, 2, at);
}
static RavelVoice *voice(size_t track, uint64_t at)
{
    if (!engine_on()) return nil;
    RavelVoice *v = g_voices[@(track)];
    if (!v) {
        v = [RavelVoice new];
        AudioComponentDescription d = { kAudioUnitType_MusicDevice, kAudioUnitSubType_DLSSynth, kAudioUnitManufacturer_Apple, 0, 0 };
        v->unit = [[AVAudioUnitMIDIInstrument alloc] initWithAudioComponentDescription:d];
        v->program = -1;
        [g_engine attachNode:v->unit];
        [g_engine connect:v->unit to:g_engine.mainMixerNode format:nil];
        g_voices[@(track)] = v;
        if (!engine_on()) return nil;
    }
    int named = v->own ? v->program : ravel_instrument(track);  /* (the track may have another name since) */
    if (named != v->program) set_program(v, named, at);
    return v;
}
static void own_send(size_t track, const unsigned char *msg, size_t n, uint64_t at)
{
    RavelVoice *v = voice(track, at);
    if (!v || msg[0] >= 0xF0) return;
    unsigned char m[3] = { msg[0], n > 1 ? msg[1] : 0, n > 2 ? msg[2] : 0 };
    int kind = m[0] & 0xF0, channel = m[0] & 0x0F;
    if (kind == 0xC0) {
        if (channel != DRUM_CHANNEL && v->program != DRUMS) { v->own = YES; set_program(v, m[1], at); }
        return;
    }
    /* (the editor's dynamics may be on CC1, a vibrato here; its bank changes name another instrument's sounds) */
    if (kind == 0xB0 && (m[1] == 1 || m[1] == 0 || m[1] == 32)) return;
    if (v->program == DRUMS) m[0] = (unsigned char)(kind | DRUM_CHANNEL);
    send_at(v->unit.audioUnit, m, n, at);
}
static void own_quiet(void)
{
    if (!g_engine) return;
    if (!g_offline) dispatch_sync(g_queue, ^{ g_due.length = 0; });
    for (RavelVoice *v in g_voices.allValues)
        for (int c = 0; c < 16; c++) for (int cc = 120; cc < 124; cc += 3) MusicDeviceMIDIEvent(v->unit.audioUnit, 0xB0 | c, cc, 0, 0);
}
void ravel_sound_clear(void);
/* the file closed: its tracks' instruments let go (the next one's tracks have the same numbers) */
void ravel_sound_clear(void)
{
    own_quiet();
    for (RavelVoice *v in g_voices.allValues) [g_engine detachNode:v->unit];
    [g_voices removeAllObjects];
    [g_engine stop];
}
double ravel_sound_peak(double secs)
{
    if (!g_offline || !g_engine.running) return 0;
    AVAudioPCMBuffer *b = [[AVAudioPCMBuffer alloc] initWithPCMFormat:g_engine.manualRenderingFormat frameCapacity:4096];
    double most = 0;
    for (double left = secs * 44100; left > 0; left -= 4096) {
        if ([g_engine renderOffline:4096 toBuffer:b error:NULL] != AVAudioEngineManualRenderingStatusSuccess) return -1;
        for (AVAudioFrameCount i = 0; i < b.frameLength; i++) most = fmax(most, fabs(b.floatChannelData[0][i]));
    }
    return most;
}

/* ---- MIDI ports ---- */

static NSString *name_of(MIDIEndpointRef e)
{
    CFStringRef s = NULL;
    if (MIDIObjectGetStringProperty(e, kMIDIPropertyDisplayName, &s) || !s) return @"";
    return CFBridgingRelease(s);
}
static MIDIEndpointRef port_named(NSString *name)
{
    for (ItemCount i = 0; g_client && i < MIDIGetNumberOfDestinations(); i++) {
        MIDIEndpointRef e = MIDIGetDestination(i);
        if ([name_of(e) isEqualToString:name]) return e;
    }
    return 0;
}
/* a packet's messages, one by one (a keyboard's port gives them whole; a sysex, or the clock, isn't for the score) */
static void taken(const MIDIPacketList *list, void *port, void *source)
{
    (void)port; (void)source;
    const MIDIPacket *p = &list->packet[0];
    for (UInt32 i = 0; i < list->numPackets; i++, p = MIDIPacketNext(p)) {
        uint64_t at = p->timeStamp ?: mach_absolute_time();
        for (UInt16 k = 0; k < p->length;) {
            unsigned char s = p->data[k];
            if (s < 0x80 || s >= 0xF0) { k++; continue; }
            UInt16 n = (s & 0xE0) == 0xC0 ? 2 : 3;
            if (k + n > p->length) break;
            unsigned m = s | (unsigned)p->data[k + 1] << 8 | (unsigned)(n > 2 ? p->data[k + 2] : 0) << 16;
            k += n;
            dispatch_async(dispatch_get_main_queue(), ^{
                unsigned char msg[3] = { m & 0xFF, m >> 8 & 0x7F, m >> 16 & 0x7F };
                uint64_t now = mach_absolute_time();
                ravel_played(msg, n, now > at ? (now - at) / ticks_a_second() : 0);
            });
        }
    }
}
/* every keyboard there is, listened to (its own port left out: it would hear itself) */
static void hear_keyboards(void)
{
    NSMutableSet<NSNumber *> *there = [NSMutableSet set];
    for (ItemCount i = 0; i < MIDIGetNumberOfSources(); i++) {
        MIDIEndpointRef e = MIDIGetSource(i);
        if (!e || e == g_source) continue;
        [there addObject:@(e)];
        if (![g_listened containsObject:@(e)]) MIDIPortConnectSource(g_in, e, NULL);
    }
    g_listened = there;
}
static void port_send(MIDIEndpointRef to, const unsigned char *msg, size_t n, uint64_t at)
{
    MIDIPacketList list;
    MIDIPacket *p = MIDIPacketListInit(&list);
    p = MIDIPacketListAdd(&list, sizeof list, p, at, n, msg);
    if (!p) return;
    if (to == g_source) MIDIReceived(g_source, &list); else MIDISend(g_out, to, &list);
}
static MIDIEndpointRef picked(void)
{
    if (g_offline || [g_output isEqualToString:kOwn]) return 0;
    return [g_output isEqualToString:kPort] ? g_source : port_named(g_output);
}

/* ---- for the app ---- */

void ravel_send(size_t track, const unsigned char *msg, size_t n, double wait);
void ravel_send(size_t track, const unsigned char *msg, size_t n, double wait)
{
    if (!n || n > 3) return;                                    /* (a sysex isn't played) */
    uint64_t at = mach_absolute_time() + (uint64_t)(wait * ticks_a_second());
    MIDIEndpointRef to = picked();
    if (to) port_send(to, msg, n, at); else own_send(track, msg, n, at);
}
NSArray<NSString *> *ravel_outputs(void)
{
    NSMutableArray<NSString *> *a = [NSMutableArray arrayWithObject:kOwn];
    if (g_source) [a addObject:kPort];
    for (ItemCount i = 0; g_client && i < MIDIGetNumberOfDestinations(); i++) {
        NSString *n = name_of(MIDIGetDestination(i));
        if (n.length && ![a containsObject:n]) [a addObject:n];
    }
    if (![a containsObject:g_output]) [a addObject:g_output];   /* (unplugged: still the one picked) */
    return a;
}
NSString *ravel_output(void) { return g_output; }
void ravel_output_set(NSString *name)
{
    own_quiet();
    MIDIEndpointRef was = picked();
    if (was) for (unsigned char c = 0; c < 16; c++) port_send(was, (unsigned char[]){ (unsigned char)(0xB0 | c), 123, 0 }, 3, mach_absolute_time());
    g_output = [name copy];
    if (!g_offline) [NSUserDefaults.standardUserDefaults setObject:g_output forKey:kSetting];
}
void ravel_sound_start(BOOL offline)
{
    g_offline = offline;
    g_output = (offline ? nil : [NSUserDefaults.standardUserDefaults stringForKey:kSetting]) ?: kOwn;
    if (offline) return;
    g_due = [NSMutableData data];
    g_queue = dispatch_queue_create("ravel.sound", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INTERACTIVE, 0));
    g_timer = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, DISPATCH_TIMER_STRICT, g_queue);
    dispatch_source_set_event_handler(g_timer, ^{ send_due(); });
    dispatch_source_set_timer(g_timer, DISPATCH_TIME_FOREVER, DISPATCH_TIME_FOREVER, 0);
    dispatch_resume(g_timer);
    /* (another output device, or its rate: the engine stops by itself, and goes on at the next note) */
    if (MIDIClientCreateWithBlock(CFSTR("Ravel"), &g_client, ^(const MIDINotification *n) {
            if (n->messageID == kMIDIMsgSetupChanged) dispatch_async(dispatch_get_main_queue(), ^{ hear_keyboards(); });
        })) { g_client = 0; return; }
    MIDIOutputPortCreate(g_client, CFSTR("Out"), &g_out);
    MIDIInputPortCreate(g_client, CFSTR("In"), taken, NULL, &g_in);
    MIDISourceCreate(g_client, CFSTR("Ravel"), &g_source);
    hear_keyboards();
}
void ravel_sound_stop(void)
{
    own_quiet();
    [g_engine stop];
    if (g_client) MIDIClientDispose(g_client);
    g_client = 0; g_source = 0;
}
