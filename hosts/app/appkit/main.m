#import "ravel_app.h"

int main(void)
{
    @autoreleasepool {
        NSApplication *app = NSApplication.sharedApplication;
        RavelApp *ravel = [RavelApp new];
        app.activationPolicy = NSApplicationActivationPolicyRegular;
        app.delegate = ravel;            /* (not kept by it: ravel lives as long as run does) */
        [app run];
        (void)ravel;
    }
    return 0;
}
