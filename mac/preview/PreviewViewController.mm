#import <Cocoa/Cocoa.h>
#import <Quartz/Quartz.h>
#import <os/log.h>

#import "CQLReaderService.h"
#import "CQLViewerView.h"

// Named in Info.plist.
@interface PreviewViewController : NSViewController <QLPreviewingController>
@end

@implementation PreviewViewController

+ (void)initialize {
    if (self == PreviewViewController.class) CQLUseReaderService(0);
}

- (void)loadView {
    self.view = [[CQLViewerView alloc] initWithFrame:NSMakeRect(0, 0, 900, 640)];
    self.preferredContentSize = NSMakeSize(900, 640);
}

- (void)preparePreviewOfFileAtURL:(NSURL *)url completionHandler:(void (^)(NSError *))handler {
    os_log_t log = os_log_create("io.github.furkansariboga.CADQuickLook", "preview");
    os_log(log, "Preparing a preview (.%{public}@)", url.pathExtension.lowercaseString);
    // Quick Look shows nothing until the handler runs. Wait a moment, so that
    // small files appear at once, but then let the spinner be seen.
    __block void (^pending)(NSError *) = handler;
    void (^ready)(void) = ^{
        if (pending) pending(nil);
        pending = nil;
    };
    [(CQLViewerView *)self.view loadURL:url
                             completion:^(NSError *error) {
                                 // The view shows the message itself.
                                 if (error) os_log_error(log, "The file can't be shown: %{public}@", error.localizedDescription);
                                 else os_log(log, "Showing the model");
                                 ready();
                             }];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC * 4 / 10), dispatch_get_main_queue(), ready);
}

- (void)viewDidDisappear {
    [super viewDidDisappear];
    [(CQLViewerView *)self.view cancel];
}

@end
