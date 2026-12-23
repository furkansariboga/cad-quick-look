#import <AppKit/AppKit.h>
#import <QuickLookThumbnailing/QuickLookThumbnailing.h>

#import "CQLModelLoader.h"
#import "CQLReaderService.h"

// Named in Info.plist.
@interface ThumbnailProvider : QLThumbnailProvider
@end

// Finder asks for many thumbnails at once. Huge files keep their plain icon.
static const unsigned long long kMaxFileSize = 150000000;
static const NSTimeInterval kMaxSeconds = 25;

@implementation ThumbnailProvider

+ (void)initialize {
    if (self == ThumbnailProvider.class) CQLUseReaderService(10);
}

- (void)provideThumbnailForFileRequest:(QLFileThumbnailRequest *)request
                     completionHandler:(void (^)(QLThumbnailReply *, NSError *))handler {
    NSNumber *size = nil;
    [request.fileURL getResourceValue:&size forKey:NSURLFileSizeKey error:nil];
    if (size.unsignedLongLongValue > kMaxFileSize) {
        handler(nil, [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadTooLargeError userInfo:nil]);
        return;
    }
    NSError *error = nil;
    NSDate *limit = [NSDate dateWithTimeIntervalSinceNow:kMaxSeconds];
    CQLLoadedModel *model = [CQLLoadedModel modelWithContentsOfURL:request.fileURL
                                                         cancelled:^{ return (BOOL)(limit.timeIntervalSinceNow < 0); }
                                                             error:&error];
    CGFloat side = MIN(request.maximumSize.width, request.maximumSize.height);
    uint32_t pixels = (uint32_t)MAX(16, MIN(1024, side * request.scale));
    CGImageRef image = [model newThumbnailWithWidth:pixels height:pixels];
    if (!image) {
        handler(nil, error ?: [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadUnknownError userInfo:nil]);
        return;
    }
    id owned = CFBridgingRelease(image);
    handler([QLThumbnailReply replyWithContextSize:NSMakeSize(side, side)
                                      drawingBlock:^BOOL(CGContextRef context) {
                                          // The context is in pixels, not in points, on some systems.
                                          CGContextDrawImage(context, CGContextGetClipBoundingBox(context), (__bridge CGImageRef)owned);
                                          return YES;
                                      }],
            nil);
}

@end
