#import <Cocoa/Cocoa.h>

NS_ASSUME_NONNULL_BEGIN

typedef NS_ENUM(NSInteger, CQLTool) { CQLToolRotate, CQLToolMove, CQLToolZoom };

// Shows a CAD file, with zoom, move and rotate for a mouse and a trackpad.
@interface CQLViewerView : NSView

// Loads in the background and shows a spinner, or a message if it fails.
// `completion` runs on the main thread, and not at all after a newer load.
- (void)loadURL:(NSURL *)url completion:(nullable void (^)(NSError *_Nullable error))completion;
- (void)cancel;

@property(nonatomic) CQLTool tool;

// For tests.
@property(nonatomic, readonly) NSView *eventView;
@property(nonatomic, readonly) NSDictionary<NSString *, NSNumber *> *cameraState;
- (NSImage *)snapshot;

@end

NS_ASSUME_NONNULL_END
