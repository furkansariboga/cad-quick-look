#import "CQLViewerView.h"

#import <SceneKit/SceneKit.h>
#import <os/log.h>

#import "CQLScene.h"

#include <atomic>
#include <cmath>
#include <memory>

@class CQLEventView;

@interface CQLViewerView ()
- (void)rotateBy:(NSPoint)delta;
- (void)beginRotationAt:(NSPoint)point;
- (void)moveBy:(NSPoint)delta;
- (void)zoomBy:(double)factor at:(NSPoint)point;
- (void)rollBy:(double)radians;
- (void)fit;
@end

// Receives all mouse and trackpad events. Points are from the center, y up.
@interface CQLEventView : NSView
@property(nonatomic, weak) CQLViewerView *viewer;
@end

@implementation CQLEventView {
    NSPoint _last, _start;
    BOOL _moved;
    CQLTool _dragTool;
}

// Quick Look moves its window when the background is dragged, and its panel
// isn't always the key window. Both must not get in the way.
- (BOOL)mouseDownCanMoveWindow { return NO; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
// Space, Escape and the arrow keys belong to Quick Look.
- (BOOL)acceptsFirstResponder { return NO; }

- (NSPoint)pointOf:(NSEvent *)event {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    return NSMakePoint(p.x - NSMidX(self.bounds), p.y - NSMidY(self.bounds));
}

- (void)beginDrag:(NSEvent *)event tool:(CQLTool)tool {
    _last = _start = [self pointOf:event];
    _moved = NO;
    _dragTool = tool;
    if (tool == CQLToolRotate) [self.viewer beginRotationAt:_start];
}
- (void)continueDrag:(NSEvent *)event {
    NSPoint p = [self pointOf:event];
    NSPoint delta = NSMakePoint(p.x - _last.x, p.y - _last.y);
    if (delta.x == 0 && delta.y == 0) return;
    _last = p;
    _moved = YES;
    switch (_dragTool) {
        case CQLToolRotate: [self.viewer rotateBy:delta]; break;
        case CQLToolMove: [self.viewer moveBy:delta]; break;
        case CQLToolZoom: [self.viewer zoomBy:exp(delta.y * 0.01) at:_start]; break;
    }
}

- (void)mouseDown:(NSEvent *)event {
    NSEventModifierFlags flags = event.modifierFlags;
    CQLTool tool = self.viewer.tool;
    if (flags & (NSEventModifierFlagShift | NSEventModifierFlagControl)) tool = CQLToolMove;
    else if (flags & NSEventModifierFlagOption) tool = CQLToolZoom;
    [self beginDrag:event tool:tool];
}
- (void)mouseDragged:(NSEvent *)event { [self continueDrag:event]; }
- (void)mouseUp:(NSEvent *)event {
    if (event.clickCount == 2 && !_moved) [self.viewer fit];
}
- (void)rightMouseDown:(NSEvent *)event { [self beginDrag:event tool:CQLToolMove]; }
- (void)rightMouseDragged:(NSEvent *)event { [self continueDrag:event]; }
- (void)rightMouseUp:(NSEvent *)event {}
- (void)otherMouseDown:(NSEvent *)event { [self beginDrag:event tool:CQLToolMove]; }
- (void)otherMouseDragged:(NSEvent *)event { [self continueDrag:event]; }
- (void)otherMouseUp:(NSEvent *)event {}

- (void)scrollWheel:(NSEvent *)event {
    // A trackpad (and a Magic Mouse) reports phases, a wheel doesn't.
    BOOL touch = event.phase != NSEventPhaseNone || event.momentumPhase != NSEventPhaseNone;
    double dx = event.scrollingDeltaX, dy = event.scrollingDeltaY;
    if (touch && !(event.modifierFlags & (NSEventModifierFlagOption | NSEventModifierFlagCommand))) {
        [self.viewer moveBy:NSMakePoint(dx, -dy)];
        return;
    }
    double amount = fabs(dy) >= fabs(dx) ? dy : dx;  // Shift swaps the axes
    // Rolling the wheel away enlarges, whatever the scroll direction setting is.
    if (event.isDirectionInvertedFromDevice) amount = -amount;
    double step = event.hasPreciseScrollingDeltas ? 0.01 : 0.12;
    [self.viewer zoomBy:exp(MAX(-0.7, MIN(0.7, amount * step))) at:[self pointOf:event]];
}
- (void)magnifyWithEvent:(NSEvent *)event { [self.viewer zoomBy:MAX(0.2, 1 + event.magnification) at:[self pointOf:event]]; }
- (void)rotateWithEvent:(NSEvent *)event { [self.viewer rollBy:event.rotation * M_PI / 180]; }
- (void)smartMagnifyWithEvent:(NSEvent *)event { [self.viewer fit]; }

- (BOOL)isAccessibilityElement { return YES; }
- (NSAccessibilityRole)accessibilityRole { return NSAccessibilityImageRole; }
- (NSString *)accessibilityLabel { return @"3D model"; }

@end

// Controls that react to the first click, although Quick Look isn't active.
@interface CQLButton : NSButton
@end
@implementation CQLButton
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (BOOL)acceptsFirstResponder { return NO; }
@end
@interface CQLSegments : NSSegmentedControl
@end
@implementation CQLSegments
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (BOOL)acceptsFirstResponder { return NO; }
@end
@interface CQLPopUp : NSPopUpButton
@end
@implementation CQLPopUp
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (BOOL)acceptsFirstResponder { return NO; }
@end

@implementation CQLViewerView {
    SCNView *_sceneView;
    CQLEventView *_eventView;
    NSVisualEffectView *_bar;
    CQLSegments *_tools;
    NSTextField *_info, *_message;
    NSProgressIndicator *_spinner;
    SCNNode *_cameraNode, *_edges;
    CQLLoadedModel *_model;
    CQLCamera *_camera;
    std::shared_ptr<std::atomic<bool>> _stop;
}

- (instancetype)initWithFrame:(NSRect)frame {
    if ((self = [super initWithFrame:frame])) [self setUp];
    return self;
}
- (instancetype)initWithCoder:(NSCoder *)coder {
    if ((self = [super initWithCoder:coder])) [self setUp];
    return self;
}

- (void)setUp {
    _camera = cql_camera_new();
    NSAutoresizingMaskOptions fill = NSViewWidthSizable | NSViewHeightSizable;

    _sceneView = [[SCNView alloc] initWithFrame:self.bounds options:nil];
    _sceneView.autoresizingMask = fill;
    _sceneView.antialiasingMode = SCNAntialiasingModeMultisampling4X;
    _sceneView.allowsCameraControl = NO;
    _sceneView.hidden = YES;
    [self addSubview:_sceneView];

    _eventView = [[CQLEventView alloc] initWithFrame:self.bounds];
    _eventView.autoresizingMask = fill;
    _eventView.viewer = self;

    _message = [NSTextField wrappingLabelWithString:@""];
    _message.alignment = NSTextAlignmentCenter;
    _message.textColor = NSColor.secondaryLabelColor;
    _message.selectable = NO;
    _spinner = [[NSProgressIndicator alloc] initWithFrame:NSZeroRect];
    _spinner.style = NSProgressIndicatorStyleSpinning;
    _spinner.displayedWhenStopped = NO;
    _info = [NSTextField labelWithString:@""];
    _info.font = [NSFont monospacedDigitSystemFontOfSize:11 weight:NSFontWeightRegular];
    _info.textColor = NSColor.secondaryLabelColor;
    _info.lineBreakMode = NSLineBreakByTruncatingTail;
    [_info setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow forOrientation:NSLayoutConstraintOrientationHorizontal];
    [self setUpBar];

    for (NSView *v in @[ _message, _spinner, _info, _bar ]) {
        v.translatesAutoresizingMaskIntoConstraints = NO;
        [self addSubview:v];
    }
    // Only the bar may take clicks away from the model.
    [self addSubview:_eventView positioned:NSWindowBelow relativeTo:_bar];
    [NSLayoutConstraint activateConstraints:@[
        [_message.centerXAnchor constraintEqualToAnchor:self.centerXAnchor],
        [_message.centerYAnchor constraintEqualToAnchor:self.centerYAnchor],
        [_message.widthAnchor constraintLessThanOrEqualToAnchor:self.widthAnchor constant:-40],
        [_spinner.centerXAnchor constraintEqualToAnchor:self.centerXAnchor],
        [_spinner.centerYAnchor constraintEqualToAnchor:self.centerYAnchor],
        [_info.leadingAnchor constraintEqualToAnchor:self.leadingAnchor constant:12],
        [_info.trailingAnchor constraintLessThanOrEqualToAnchor:self.trailingAnchor constant:-12],
        [_info.topAnchor constraintEqualToAnchor:self.topAnchor constant:10],
        [_bar.centerXAnchor constraintEqualToAnchor:self.centerXAnchor],
        [_bar.bottomAnchor constraintEqualToAnchor:self.bottomAnchor constant:-12],
    ]];
    [self updateLayoutForSize];
}

- (void)setUpBar {
    _tools = [CQLSegments segmentedControlWithLabels:@[ @"Rotate", @"Move", @"Zoom" ]
                                        trackingMode:NSSegmentSwitchTrackingSelectOne
                                              target:self
                                              action:@selector(chooseTool:)];
    _tools.selectedSegment = CQLToolRotate;
    _tools.toolTip = @"What dragging does. Shift-drag always moves.";
    [_tools setAccessibilityLabel:@"Drag tool"];
    CQLButton * (^button)(NSString *, NSString *, SEL) = ^(NSString *title, NSString *help, SEL action) {
        CQLButton *b = [CQLButton buttonWithTitle:title target:self action:action];
        b.toolTip = help;
        [b setAccessibilityLabel:help];
        return b;
    };
    CQLPopUp *views = [[CQLPopUp alloc] initWithFrame:NSZeroRect pullsDown:YES];
    [views addItemsWithTitles:@[ @"View", @"Isometric", @"Front", @"Back", @"Left", @"Right", @"Top", @"Bottom" ]];
    views.target = self;
    views.action = @selector(chooseView:);
    views.toolTip = @"Standard views";

    NSStackView *stack = [NSStackView stackViewWithViews:@[
        _tools, button(@"−", @"Zoom out", @selector(zoomOut:)), button(@"+", @"Zoom in", @selector(zoomIn:)),
        button(@"Fit", @"Show the whole model", @selector(fitAction:)), views
    ]];
    stack.spacing = 6;
    stack.edgeInsets = NSEdgeInsetsMake(6, 8, 6, 8);
    stack.translatesAutoresizingMaskIntoConstraints = NO;
    for (NSControl *c in stack.arrangedSubviews) c.controlSize = NSControlSizeSmall;

    _bar = [[NSVisualEffectView alloc] initWithFrame:NSZeroRect];
    _bar.material = NSVisualEffectMaterialPopover;
    _bar.blendingMode = NSVisualEffectBlendingModeWithinWindow;
    _bar.state = NSVisualEffectStateActive;
    _bar.wantsLayer = YES;
    _bar.layer.cornerRadius = 8;
    _bar.layer.masksToBounds = YES;
    _bar.hidden = YES;
    [_bar addSubview:stack];
    [NSLayoutConstraint activateConstraints:@[
        [stack.leadingAnchor constraintEqualToAnchor:_bar.leadingAnchor], [stack.trailingAnchor constraintEqualToAnchor:_bar.trailingAnchor],
        [stack.topAnchor constraintEqualToAnchor:_bar.topAnchor], [stack.bottomAnchor constraintEqualToAnchor:_bar.bottomAnchor]
    ]];
}

- (void)dealloc {
    if (_stop) *_stop = true;
    cql_camera_free(_camera);
}

#pragma mark Loading

- (void)cancel {
    if (_stop) *_stop = true;
    _stop = nullptr;
}

- (void)loadURL:(NSURL *)url completion:(void (^)(NSError *))completion {
    [self cancel];
    auto stop = std::make_shared<std::atomic<bool>>(false);
    _stop = stop;
    _message.stringValue = @"";
    _info.stringValue = @"";
    _model = nil;  // also keeps the bar away
    _sceneView.scene = nil;
    _edges = nil;
    _sceneView.hidden = _bar.hidden = YES;
    [_spinner startAnimation:nil];
    __weak CQLViewerView *weakSelf = self;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSError *error = nil;
        CQLLoadedModel *model = [CQLLoadedModel modelWithContentsOfURL:url cancelled:^{ return (BOOL)stop->load(); } error:&error];
        SCNNode *surfaces = model ? CQLMakeSurfaceNode(model) : nil;
        SCNNode *edges = model ? CQLMakeEdgeNode(model) : nil;
        dispatch_async(dispatch_get_main_queue(), ^{
            CQLViewerView *view = weakSelf;
            if (!view || *stop) return;
            [view->_spinner stopAnimation:nil];
            if (model) [view showModel:model surfaces:surfaces edges:edges];
            else view->_message.stringValue = error.localizedDescription;
            if (completion) completion(error);
        });
    });
}

- (void)showModel:(CQLLoadedModel *)model surfaces:(SCNNode *)surfaces edges:(SCNNode *)edges {
    SCNScene *scene = [SCNScene scene];
    [scene.rootNode addChildNode:surfaces];
    if (edges) [scene.rootNode addChildNode:edges];
    _edges = edges;

    // The lights move with the camera, like a lamp on the viewer's shoulder.
    _cameraNode = [SCNNode node];
    _cameraNode.camera = [SCNCamera camera];
    _cameraNode.camera.usesOrthographicProjection = YES;
    void (^light)(SCNLightType, CGFloat, CGFloat, CGFloat) = ^(SCNLightType type, CGFloat intensity, CGFloat pitch, CGFloat yaw) {
        SCNNode *node = [SCNNode node];
        node.light = [SCNLight light];
        node.light.type = type;
        node.light.intensity = intensity;
        node.eulerAngles = SCNVector3Make(pitch, yaw, 0);
        [self->_cameraNode addChildNode:node];
    };
    light(SCNLightTypeAmbient, 260, 0, 0);
    light(SCNLightTypeDirectional, 720, -0.6, -0.45);
    light(SCNLightTypeDirectional, 260, 0.3, 0.8);
    [scene.rootNode addChildNode:_cameraNode];

    _model = model;
    _sceneView.scene = scene;
    _sceneView.pointOfView = _cameraNode;
    _sceneView.hidden = _bar.hidden = NO;
    _info.stringValue = [NSString stringWithFormat:@"%@  ·  %@", model.sizeDescription, model.countDescription];
    cql_camera_set_model(_camera, model.handle);
    [self updateBackground];
    [self updateLayoutForSize];
#ifdef CQL_SELF_TEST
    [self performSelector:@selector(testEvents) withObject:nil afterDelay:1];
#elif defined(CQL_DIAGNOSTICS)
    for (NSNumber *delay in @[ @1, @3, @6 ]) [self performSelector:@selector(writeTimedDiagnostics) withObject:nil afterDelay:delay.doubleValue];
#endif
}

#pragma mark Camera

- (void)updateCamera {
    if (!_model) return;
    CQLCameraState s;
    cql_camera_state(_camera, &s);
    [SCNTransaction begin];
    SCNTransaction.disableActions = YES;
    _cameraNode.position = SCNVector3Make(s.eye[0], s.eye[1], s.eye[2]);
    _cameraNode.orientation = SCNVector4Make(s.quaternion[0], s.quaternion[1], s.quaternion[2], s.quaternion[3]);
    _cameraNode.camera.orthographicScale = s.halfHeight;
    _cameraNode.camera.zNear = s.nearPlane;
    _cameraNode.camera.zFar = s.farPlane;
    // Edges lie exactly on the surfaces. Without perspective, moving them toward
    // the viewer changes nothing but their depth.
    double lift = MIN(s.radius * 0.004, s.halfHeight * 0.01);
    SCNVector3 front = _cameraNode.worldFront;
    _edges.position = SCNVector3Make(-front.x * lift, -front.y * lift, -front.z * lift);
    [SCNTransaction commit];
#ifdef CQL_DIAGNOSTICS
    [self recordDiagnostics];
#endif
}

- (void)beginRotationAt:(NSPoint)p {
    if (_model) cql_camera_begin_rotation(_camera, _model.handle, p.x, p.y);
}
- (void)rotateBy:(NSPoint)d {
    cql_camera_rotate(_camera, d.x, d.y);
    [self updateCamera];
}
- (void)moveBy:(NSPoint)d {
    cql_camera_pan(_camera, d.x, d.y);
    [self updateCamera];
}
- (void)zoomBy:(double)factor at:(NSPoint)p {
    cql_camera_zoom(_camera, factor, p.x, p.y);
    [self updateCamera];
}
- (void)rollBy:(double)radians {
    cql_camera_roll(_camera, radians);
    [self updateCamera];
}
- (void)fit {
    cql_camera_fit(_camera);
    [self updateCamera];
}

- (void)chooseTool:(id)sender { _tool = (CQLTool)_tools.selectedSegment; }
- (void)setTool:(CQLTool)tool {
    _tool = tool;
    _tools.selectedSegment = tool;
}
- (void)zoomIn:(id)sender { [self zoomBy:1.4 at:NSZeroPoint]; }
- (void)zoomOut:(id)sender { [self zoomBy:1 / 1.4 at:NSZeroPoint]; }
- (void)fitAction:(id)sender { [self fit]; }
- (void)chooseView:(NSPopUpButton *)sender {
    if (sender.indexOfSelectedItem < 1) return;
    cql_camera_set_standard_view(_camera, (CQLStandardView)(sender.indexOfSelectedItem - 1));
    [self updateCamera];
}

#pragma mark Appearance

- (void)updateLayoutForSize {
    NSSize size = self.bounds.size;
    cql_camera_set_viewport(_camera, size.width, size.height);
    // In a Finder column there is only room for the model.
    _tools.hidden = size.width < 420;
    _bar.hidden = !_model || size.width < 260 || size.height < 160;
    _info.hidden = size.height < 160;
    [self updateCamera];
}
- (void)setFrameSize:(NSSize)size {
    [super setFrameSize:size];
    if (_camera) [self updateLayoutForSize];
}
- (void)updateBackground {
    BOOL dark = [[self.effectiveAppearance bestMatchFromAppearancesWithNames:@[ NSAppearanceNameAqua, NSAppearanceNameDarkAqua ]]
        isEqual:NSAppearanceNameDarkAqua];
    CGFloat gray = dark ? 0.30 : 0.95;  // dark edges must stay visible
    _sceneView.backgroundColor = [NSColor colorWithSRGBRed:gray green:gray blue:gray + 0.01 alpha:1];
}
- (void)viewDidChangeEffectiveAppearance {
    [super viewDidChangeEffectiveAppearance];
    [self updateBackground];
}
- (BOOL)mouseDownCanMoveWindow { return NO; }

#pragma mark Tests

- (NSView *)eventView { return _eventView; }
- (NSDictionary *)cameraState {
    CQLCameraState s;
    cql_camera_state(_camera, &s);
    return @{
        @"qx" : @(s.quaternion[0]), @"qy" : @(s.quaternion[1]), @"qz" : @(s.quaternion[2]), @"qw" : @(s.quaternion[3]),
        @"x" : @(s.eye[0]), @"y" : @(s.eye[1]), @"z" : @(s.eye[2]), @"halfHeight" : @(s.halfHeight), @"magnification" : @(s.magnification)
    };
}
- (NSImage *)snapshot { return [_sceneView snapshot]; }

#ifdef CQL_DIAGNOSTICS
// Only in test builds: writes what the extension shows to the system log, which
// tests/verify_quicklook.py reads.
- (void)recordDiagnostics {
    [NSObject cancelPreviousPerformRequestsWithTarget:self selector:@selector(writeDiagnostics) object:nil];
    [self performSelector:@selector(writeDiagnostics) withObject:nil afterDelay:0.15];
}
#ifdef CQL_SELF_TEST
// Quick Look forwards no synthetic events to an extension, so the test build
// sends them itself, through its real window and the normal search for the view.
- (void)testEvents {
    static os_log_t log = os_log_create("io.github.furkansariboga.CADQuickLook", "diagnostics");
    NSWindow *window = self.window;
    NSPoint center = [self convertPoint:NSMakePoint(NSMidX(self.bounds), NSMidY(self.bounds)) toView:nil];
    void (^mouse)(NSEventType, int, NSEventModifierFlags) = ^(NSEventType type, int i, NSEventModifierFlags flags) {
        [window sendEvent:[NSEvent mouseEventWithType:type location:NSMakePoint(center.x + i * 12, center.y + i * 5) modifierFlags:flags
                                            timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:window.windowNumber
                                              context:nil eventNumber:i clickCount:1 pressure:1]];
    };
    void (^drag)(NSEventType, NSEventType, NSEventType, NSEventModifierFlags) = ^(NSEventType down, NSEventType move, NSEventType up, NSEventModifierFlags flags) {
        mouse(down, 0, flags);
        for (int i = 1; i <= 8; ++i) mouse(move, i, flags);
        mouse(up, 8, flags);
    };
    void (^scroll)(bool, int, int) = ^(bool trackpad, int dx, int dy) {
        for (int i = 0; i < 4; ++i) {
            CGEventRef e = CGEventCreateScrollWheelEvent(nullptr, trackpad ? kCGScrollEventUnitPixel : kCGScrollEventUnitLine, 2, dy, dx);
            if (trackpad) {
                CGEventSetIntegerValueField(e, kCGScrollWheelEventIsContinuous, 1);
                CGEventSetIntegerValueField(e, kCGScrollWheelEventScrollPhase, i == 0 ? 1 : i == 3 ? 4 : 2);
            }
            [[window.contentView hitTest:[window.contentView.superview convertPoint:center fromView:nil]] scrollWheel:[NSEvent eventWithCGEvent:e]];
            CFRelease(e);
        }
    };
    NSArray *steps = @[
        @[ @"rotated by a drag", ^{ drag(NSEventTypeLeftMouseDown, NSEventTypeLeftMouseDragged, NSEventTypeLeftMouseUp, 0); } ],
        @[ @"moved by a right-drag", ^{ drag(NSEventTypeRightMouseDown, NSEventTypeRightMouseDragged, NSEventTypeRightMouseUp, 0); } ],
        @[ @"moved by a shift-drag", ^{ drag(NSEventTypeLeftMouseDown, NSEventTypeLeftMouseDragged, NSEventTypeLeftMouseUp, NSEventModifierFlagShift); } ],
        @[ @"zoomed by a wheel", ^{ scroll(false, 0, 2); } ],
        @[ @"moved by two fingers", ^{ scroll(true, -15, 10); } ]
    ];
    for (NSUInteger i = 0; i < steps.count; ++i)
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(i * 0.6 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
            os_log(log, "expect %{public}@", steps[i][0]);
            ((void (^)(void))steps[i][1])();
        });
}
#endif
- (void)writeTimedDiagnostics { [self writeDiagnostics]; }
- (void)writeDiagnostics {
    static int count = 0;
    ++count;
    static os_log_t log = os_log_create("io.github.furkansariboga.CADQuickLook", "diagnostics");
    NSData *state = [NSJSONSerialization dataWithJSONObject:self.cameraState options:0 error:nil];
    os_log(log, "state %d %{public}@", count, [[NSString alloc] initWithData:state encoding:NSUTF8StringEncoding]);
    NSImage *full = [self snapshot];
    NSBitmapImageRep *small = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:nullptr pixelsWide:600 pixelsHigh:450 bitsPerSample:8 samplesPerPixel:4
                                                                        hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithBitmapImageRep:small];
    [full drawInRect:NSMakeRect(0, 0, 600, 450)];
    [NSGraphicsContext restoreGraphicsState];
    NSString *text = [[small representationUsingType:NSBitmapImageFileTypeJPEG properties:@{NSImageCompressionFactor : @0.6}] base64EncodedStringWithOptions:0];
    for (NSUInteger i = 0; i * 800 < text.length; ++i)
        os_log(log, "image %d %lu %{public}@", count, (unsigned long)i, [text substringWithRange:NSMakeRange(i * 800, MIN(800ul, text.length - i * 800))]);
}
#endif

@end
