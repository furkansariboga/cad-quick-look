#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>

#include "cad_core.h"

NS_ASSUME_NONNULL_BEGIN

// An immutable model from the Rust core.
@interface CQLLoadedModel : NSObject
@property(nonatomic, readonly) const CQLModel *handle;
@property(nonatomic, readonly) CQLModelView view;
// "40 × 30 × 20 mm", in the user's number format.
@property(nonatomic, readonly) NSString *sizeDescription;
@property(nonatomic, readonly) NSString *countDescription;

// Blocks. Returns nil when `cancelled` returned YES, or with an error.
+ (nullable instancetype)modelWithContentsOfURL:(NSURL *)url
                                      cancelled:(nullable BOOL (^)(void))cancelled
                                          error:(NSError **)error;
- (nullable CGImageRef)newThumbnailWithWidth:(uint32_t)width height:(uint32_t)height CF_RETURNS_RETAINED;
@end

NS_ASSUME_NONNULL_END
