#import <Cocoa/Cocoa.h>
#import <Quartz/Quartz.h>
#import <os/log.h>

#import "CQLReaderService.h"
#import "CQLViewerView.h"

static os_log_t previewLog(void) {
    return os_log_create("io.github.furkansariboga.CADQuickLook", "preview");
}

// Named in Info.plist.
@interface PreviewViewController : NSViewController <QLPreviewingController>
@end

@implementation PreviewViewController {
    NSURL *_loading;  // until the load ends
    void (^_ready)(void);
    BOOL _stopped;
}

+ (void)initialize {
    if (self == PreviewViewController.class) CQLUseReaderService(0);
}

- (void)loadView {
    self.view = [[CQLViewerView alloc] initWithFrame:NSMakeRect(0, 0, 900, 640)];
    self.preferredContentSize = NSMakeSize(900, 640);
}

- (void)preparePreviewOfFileAtURL:(NSURL *)url completionHandler:(void (^)(NSError *))handler {
    os_log(previewLog(), "Preparing a preview (.%{public}@)", url.pathExtension.lowercaseString);
    // Quick Look shows nothing until the handler runs. Wait a moment, so that
    // small files appear at once, but then let the spinner be seen.
    __block void (^pending)(NSError *) = handler;
    void (^ready)(void) = ^{
        if (pending) pending(nil);
        pending = nil;
    };
    _loading = url;
    _ready = ready;
    [self load];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC * 4 / 10), dispatch_get_main_queue(), ready);
}

- (void)load {
    _stopped = NO;
    __weak PreviewViewController *weakSelf = self;
    void (^ready)(void) = _ready;
    [(CQLViewerView *)self.view loadURL:_loading
                             completion:^(NSError *error) {
                                 // The view shows the message itself.
                                 if (error) os_log_error(previewLog(), "The file can't be shown: %{public}@", error.localizedDescription);
                                 else os_log(previewLog(), "Showing the model");
                                 [weakSelf loadEnded];
                                 ready();
                             }];
}

- (void)loadEnded {
    _loading = nil;
    _ready = nil;
}

// The same view can come back, for example in full screen.
- (void)viewWillAppear {
    [super viewWillAppear];
    if (_stopped && _loading) [self load];
}

- (void)viewDidDisappear {
    [super viewDidDisappear];
    _stopped = YES;
    [(CQLViewerView *)self.view cancel];
}

@end
