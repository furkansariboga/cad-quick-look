// The preview's view goes away and comes back, as in full screen or on the
// index sheet: preview-test <samples>
#import <Cocoa/Cocoa.h>
#import <Quartz/Quartz.h>

static int failures = 0;
#define CHECK(condition)                                                                       \
    do {                                                                                       \
        if (!(condition)) ++failures, printf("line %d: failed: %s\n", __LINE__, #condition); \
    } while (0)

static void wait(NSTimeInterval seconds, BOOL (^done)(void)) {
    NSDate *limit = [NSDate dateWithTimeIntervalSinceNow:seconds];
    while (!done() && limit.timeIntervalSinceNow > 0) [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.02]];
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 2) return 64;
        NSURL *file = [[NSURL fileURLWithPath:@(argv[1])] URLByAppendingPathComponent:@"bracket.stl"];
        [NSApplication sharedApplication];
        NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
        // Views appear only in a window that is open. Nobody can see this one.
        NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(-20000, -20000, 600, 400) styleMask:NSWindowStyleMaskBorderless
                                                         backing:NSBackingStoreBuffered defer:NO];
        window.alphaValue = 0;
        window.ignoresMouseEvents = YES;
        [window orderBack:nil];

        for (int early = 0; early < 2; ++early) {
            NSViewController<QLPreviewingController> *preview = [[NSClassFromString(@"PreviewViewController") alloc] init];
            NSView *view = preview.view;
            BOOL (^shown)(void) = ^{
                for (NSView *v in view.subviews)
                    if ([v isKindOfClass:NSVisualEffectView.class]) return (BOOL)!v.hidden;  // the tools
                return NO;
            };
            __block int answers = 0;
            void (^answer)(NSError *) = ^(NSError *error) {
                ++answers;
                CHECK(error == nil);
            };

            // The view goes away before the load ends, and before or after Quick Look has its answer.
            window.contentView = view;
            [preview preparePreviewOfFileAtURL:file completionHandler:answer];
            window.contentView = [[NSView alloc] init];
            if (!early) wait(1, ^{ return NO; });
            CHECK(!shown());
            window.contentView = view;
            wait(20, shown);
            CHECK(shown());
            wait(1, ^{ return NO; });
            CHECK(answers == 1);

            // What is loaded stays.
            window.contentView = [[NSView alloc] init];
            wait(0.1, ^{ return NO; });
            CHECK(shown());
            window.contentView = view;
            CHECK(shown());
            wait(0.5, ^{ return NO; });
            CHECK(shown() && answers == 1);
        }
        [window orderOut:nil];
    }
    printf(failures ? "%d checks failed\n" : "all checks passed\n", failures);
    return failures != 0;
}
