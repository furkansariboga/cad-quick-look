#import "CQLModelLoader.h"

#import <CoreGraphics/CoreGraphics.h>

static bool isCancelled(void *context) {
    return ((__bridge BOOL (^)(void))context)();
}

@implementation CQLLoadedModel {
    CQLModel *_model;
}

+ (instancetype)modelWithContentsOfURL:(NSURL *)url cancelled:(BOOL (^)(void))cancelled error:(NSError **)error {
    char message[512] = "";
    CQLModel *model = nullptr;
    BOOL scoped = [url startAccessingSecurityScopedResource];
    CQLStatus status = cql_model_load(url.fileSystemRepresentation, cancelled ? isCancelled : nullptr,
                                      (__bridge void *)cancelled, &model, message, sizeof message);
    if (scoped) [url stopAccessingSecurityScopedResource];
    if (status != CQLLoaded) {
        if (error) {
            NSString *text = @(message) ?: @"The file can't be read.";
            *error = status == CQLCancelledByCaller
                         ? [NSError errorWithDomain:NSCocoaErrorDomain code:NSUserCancelledError userInfo:nil]
                         : [NSError errorWithDomain:NSCocoaErrorDomain
                                               code:NSFileReadCorruptFileError
                                           userInfo:@{NSLocalizedDescriptionKey : text}];
        }
        return nil;
    }
    CQLLoadedModel *result = [[self alloc] init];
    result->_model = model;
    cql_model_view(model, &result->_view);
    return result;
}

- (void)dealloc {
    cql_model_free(_model);
}

- (const CQLModel *)handle {
    return _model;
}

- (NSString *)sizeDescription {
    NSNumberFormatter *format = [[NSNumberFormatter alloc] init];
    format.numberStyle = NSNumberFormatterDecimalStyle;
    double largest = MAX(_view.size[0], MAX(_view.size[1], _view.size[2]));
    format.maximumFractionDigits = largest >= 1000 ? 1 : largest >= 10 ? 2 : 4;
    if (largest < 0.001) {
        format.usesSignificantDigits = YES;
        format.maximumSignificantDigits = 3;
    }
    NSString *(^text)(double) = ^(double v) { return [format stringFromNumber:@(v)]; };
    NSString *size = [NSString stringWithFormat:@"%@ × %@ × %@", text(_view.size[0]), text(_view.size[1]), text(_view.size[2])];
    return _view.unit[0] ? [size stringByAppendingFormat:@" %@", @(_view.unit)] : size;
}

- (NSString *)countDescription {
    NSNumber *count = @(_view.indexCount / 3);
    return [NSString stringWithFormat:@"%@ triangles", [NSNumberFormatter localizedStringFromNumber:count numberStyle:NSNumberFormatterDecimalStyle]];
}

- (CGImageRef)newThumbnailWithWidth:(uint32_t)width height:(uint32_t)height {
    NSMutableData *pixels = [NSMutableData dataWithLength:(size_t)width * height * 4];
    if (!cql_model_thumbnail(_model, width, height, (uint8_t *)pixels.mutableBytes, pixels.length)) return nil;
    CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)pixels);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image = CGImageCreate(width, height, 8, 32, (size_t)width * 4, space,
                                     (CGBitmapInfo)kCGImageAlphaPremultipliedLast, provider, nullptr, true, kCGRenderingIntentDefault);
    CGColorSpaceRelease(space);
    CGDataProviderRelease(provider);
    return image;
}

@end
