// Draws the app icon from a sample part: make-icon <model> <iconset directory>
#import <Cocoa/Cocoa.h>

#import "CQLModelLoader.h"

#include <initializer_list>

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 3) return 64;
        CQLLoadedModel *model = [CQLLoadedModel modelWithContentsOfURL:[NSURL fileURLWithPath:@(argv[1])] cancelled:nil error:nil];
        if (!model) return 1;
        id part = CFBridgingRelease([model newThumbnailWithWidth:1024 height:1024]);
        for (int points : {16, 32, 128, 256, 512})
            for (int scale : {1, 2}) {
                CGFloat s = points * scale;
                CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
                CGContextRef c = CGBitmapContextCreate(nullptr, (size_t)s, (size_t)s, 8, 0, space, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
                CGContextSetInterpolationQuality(c, kCGInterpolationHigh);
                CGRect plate = CGRectInset(CGRectMake(0, 0, s, s), s * 0.1, s * 0.1);
                CGPathRef path = CGPathCreateWithRoundedRect(plate, s * 0.18, s * 0.18, nullptr);
                CGContextAddPath(c, path);
                CGContextClip(c);
                CGFloat colors[] = {0.99, 0.99, 1, 1, 0.80, 0.85, 0.91, 1};
                CGGradientRef gradient = CGGradientCreateWithColorComponents(space, colors, nullptr, 2);
                CGContextDrawLinearGradient(c, gradient, CGPointMake(0, s * 0.9), CGPointMake(0, s * 0.1), 0);
                CGContextDrawImage(c, CGRectInset(plate, s * 0.03, s * 0.03), (__bridge CGImageRef)part);
                CGImageRef image = CGBitmapContextCreateImage(c);
                NSString *name = [NSString stringWithFormat:@"icon_%dx%d%@.png", points, points, scale == 2 ? @"@2x" : @""];
                NSData *png = [[[NSBitmapImageRep alloc] initWithCGImage:image] representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
                if (![png writeToFile:[@(argv[2]) stringByAppendingPathComponent:name] atomically:YES]) return 1;
                CGImageRelease(image);
                CGGradientRelease(gradient);
                CGPathRelease(path);
                CGContextRelease(c);
                CGColorSpaceRelease(space);
            }
    }
    return 0;
}
