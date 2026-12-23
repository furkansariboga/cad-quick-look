// Shows a file in the system's own Quick Look view, which runs the installed
// extension in its separate process:
//
//   quicklook-host <file> [seconds]
//
// With a CQL_DIAGNOSTICS build installed, the extension sends mouse and trackpad
// events to itself and logs what it shows; tests/verify_quicklook.py runs this
// program and checks that. Needs no permission for screen recording or
// accessibility.
#import <Cocoa/Cocoa.h>
#import <Quartz/Quartz.h>

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc < 2) return 64;
        [NSApplication sharedApplication];
        NSApp.activationPolicy = NSApplicationActivationPolicyAccessory;
        NSURL *url = [NSURL fileURLWithPath:@(argv[1])];
        NSString *type = nil;
        [url getResourceValue:&type forKey:NSURLTypeIdentifierKey error:nil];
        printf("type %s\n", type.UTF8String);
        NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(80, 80, 400, 300) styleMask:NSWindowStyleMaskTitled
                                                         backing:NSBackingStoreBuffered defer:NO];
        window.ignoresMouseEvents = YES;  // a real mouse must not change the result
        QLPreviewView *preview = [[QLPreviewView alloc] initWithFrame:NSMakeRect(0, 0, 400, 300) style:QLPreviewViewStyleNormal];
        window.contentView = preview;
        [window orderFrontRegardless];
        preview.previewItem = url;
        // Finder's panel also grows when it opens.
        [NSAnimationContext runAnimationGroup:^(NSAnimationContext *context) {
            context.duration = 0.3;
            [window.animator setFrame:[window frameRectForContentRect:NSMakeRect(80, 80, 800, 600)] display:YES];
        }];
        NSDate *end = [NSDate dateWithTimeIntervalSinceNow:argc > 2 ? atof(argv[2]) : 8];
        while (end.timeIntervalSinceNow > 0) {
            NSEvent *e = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:end inMode:NSDefaultRunLoopMode dequeue:YES];
            if (e) [NSApp sendEvent:e];
        }
        [preview close];
    }
    return 0;
}
