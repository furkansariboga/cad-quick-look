// The host app. macOS finds the Quick Look extensions inside of it. It also
// opens CAD files in a window, and shows whether the extensions are active.
#import <Cocoa/Cocoa.h>

#import "CQLReaderService.h"
#import "CQLViewerView.h"

static NSString *const kPreviewExtension = @"io.github.furkansariboga.CADQuickLook.Preview";
// Since macOS 26, this one takes STL, OBJ and PLY files before any other app can.
static NSString *const kAppleExtension = @"com.apple.HydraQLPreviewExtension";

// Runs pluginkit, the only interface to the extension settings.
static NSString *pluginkit(NSArray<NSString *> *arguments) {
    NSTask *task = [[NSTask alloc] init];
    task.executableURL = [NSURL fileURLWithPath:@"/usr/bin/pluginkit"];
    task.arguments = arguments;
    NSPipe *pipe = [NSPipe pipe];
    task.standardOutput = pipe;
    task.standardError = [NSFileHandle fileHandleWithNullDevice];
    if (![task launchAndReturnError:nil]) return @"";
    NSData *data = [pipe.fileHandleForReading readDataToEndOfFile];
    [task waitUntilExit];
    return [[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding]
        stringByTrimmingCharactersInSet:NSCharacterSet.newlineCharacterSet];
}

@interface AppDelegate : NSObject <NSApplicationDelegate, NSWindowDelegate>
@end

@implementation AppDelegate {
    NSWindow *_welcome;
    NSTextField *_status;
    NSButton *_appleSwitch;
    NSMutableSet<NSWindow *> *_windows;
}

- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    if (_windows.count == 0) [self showWelcome:nil];
}
- (BOOL)applicationShouldHandleReopen:(NSApplication *)app hasVisibleWindows:(BOOL)visible {
    for (NSWindow *window in app.windows)
        if (window.miniaturized) return YES;  // brings it back
    if (!visible) [self showWelcome:nil];
    return NO;
}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app { return YES; }
- (void)applicationDidBecomeActive:(NSNotification *)notification { [self updateStatus]; }

#pragma mark Files

- (void)application:(NSApplication *)app openURLs:(NSArray<NSURL *> *)urls {
    for (NSURL *url in urls) [self openFile:url];
}

- (void)openFile:(NSURL *)url {
    if (!_windows) _windows = [NSMutableSet set];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 900, 640)
                                                   styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                                                             NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
                                                     backing:NSBackingStoreBuffered
                                                       defer:NO];
    window.releasedWhenClosed = NO;
    window.delegate = self;
    window.title = url.lastPathComponent;
    window.representedURL = url;
    window.minSize = NSMakeSize(320, 240);
    CQLViewerView *viewer = [[CQLViewerView alloc] initWithFrame:NSMakeRect(0, 0, 900, 640)];
    window.contentView = viewer;
    [window center];
    [window makeKeyAndOrderFront:nil];
    [_windows addObject:window];
    [viewer loadURL:url completion:nil];
    [NSDocumentController.sharedDocumentController noteNewRecentDocumentURL:url];
}

- (void)windowWillClose:(NSNotification *)notification {
    NSWindow *window = notification.object;
    if ([window.contentView isKindOfClass:CQLViewerView.class]) [(CQLViewerView *)window.contentView cancel];
    [_windows removeObject:window];
}

- (void)openDocument:(id)sender {
    NSOpenPanel *panel = [NSOpenPanel openPanel];
    panel.allowsMultipleSelection = YES;
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"  // the replacement needs macOS 11
    panel.allowedFileTypes = @[ @"step", @"stp", @"stpz", @"p21", @"iges", @"igs", @"brep", @"brp", @"stl", @"3mf", @"amf", @"obj", @"ply", @"off" ];
#pragma clang diagnostic pop
    if ([panel runModal] == NSModalResponseOK)
        for (NSURL *url in panel.URLs) [self openFile:url];
}

#pragma mark Welcome window

- (void)showWelcome:(id)sender {
    if (!_welcome) [self makeWelcome];
    [self updateStatus];
    [_welcome makeKeyAndOrderFront:nil];
}

- (void)makeWelcome {
    NSTextField * (^text)(NSString *) = ^(NSString *s) {
        NSTextField *t = [NSTextField wrappingLabelWithString:s];
        t.selectable = NO;
        t.preferredMaxLayoutWidth = 440;
        return t;
    };
    NSTextField *title = [NSTextField labelWithString:@"CAD Quick Look"];
    title.font = [NSFont boldSystemFontOfSize:20];
    _status = text(@"");
    NSTextField *help = text(@"Select a CAD file in Finder and press Space.\n\n"
                              "Rotate: drag\n"
                              "Move: two fingers on a trackpad, right-drag or Shift-drag with a mouse\n"
                              "Zoom: pinch, scroll wheel, or Option-scroll\n"
                              "Turn the picture: twist with two fingers\n"
                              "Show everything: double-click");
    NSButton *settings = [NSButton buttonWithTitle:@"Extension Settings…" target:self action:@selector(openSettings:)];
    NSButton *open = [NSButton buttonWithTitle:@"Open CAD File…" target:self action:@selector(openDocument:)];
    open.keyEquivalent = @"\r";
    NSStackView *buttons = [NSStackView stackViewWithViews:@[ settings, open ]];

    _appleSwitch = [NSButton checkboxWithTitle:@"Also use CAD Quick Look for STL, OBJ and PLY" target:self action:@selector(toggleApple:)];
    NSTextField *note = text(@"This macOS version shows these formats with its own viewer. The switch turns that viewer off for your account. "
                              "It also shows USD files, which will then use an older viewer. You can switch back at any time.");
    note.font = [NSFont systemFontOfSize:NSFont.smallSystemFontSize];
    note.textColor = NSColor.secondaryLabelColor;
    BOOL hasApple = pluginkit(@[ @"-m", @"-i", kAppleExtension ]).length > 0;

    NSStackView *stack = [NSStackView stackViewWithViews:hasApple ? @[ title, _status, help, _appleSwitch, note, buttons ]
                                                                  : @[ title, _status, help, buttons ]];
    stack.orientation = NSUserInterfaceLayoutOrientationVertical;
    stack.alignment = NSLayoutAttributeLeading;
    stack.spacing = 14;
    stack.edgeInsets = NSEdgeInsetsMake(20, 24, 20, 24);
    _welcome = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 488, 360)
                                           styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable
                                             backing:NSBackingStoreBuffered
                                               defer:NO];
    _welcome.releasedWhenClosed = NO;
    _welcome.title = @"CAD Quick Look";
    _welcome.contentView = stack;
    [_welcome center];
}

- (void)updateStatus {
    if (!_welcome) return;
    // The first character says what the user chose: + on, - off.
    NSString *own = pluginkit(@[ @"-m", @"-i", kPreviewExtension ]);
    if (own.length == 0) _status.stringValue = @"⚠️ macOS has not found the extension yet. Move this app to the Applications folder and open it again.";
    else if ([own hasPrefix:@"-"]) _status.stringValue = @"⚠️ The extension is turned off. Turn it on in the extension settings, under Quick Look.";
    else _status.stringValue = @"✅ The Quick Look extension is active.";
    _appleSwitch.state = [pluginkit(@[ @"-m", @"-i", kAppleExtension ]) hasPrefix:@"-"] ? NSControlStateValueOn : NSControlStateValueOff;
}

- (void)toggleApple:(NSButton *)sender {
    pluginkit(@[ @"-e", sender.state == NSControlStateValueOn ? @"ignore" : @"default", @"-i", kAppleExtension ]);
    [self updateStatus];
}

// The name and the year come from NSHumanReadableCopyright in Info.plist.
- (void)showAbout:(id)sender {
    NSMutableParagraphStyle *centered = [[NSMutableParagraphStyle alloc] init];
    centered.alignment = NSTextAlignmentCenter;
    NSDictionary *style = @{
        NSFontAttributeName : [NSFont systemFontOfSize:NSFont.smallSystemFontSize],
        NSForegroundColorAttributeName : NSColor.secondaryLabelColor,
        NSParagraphStyleAttributeName : centered
    };
    NSString *text = @"Free and open source, under the MIT License.\n\nSTEP, IGES and BREP files are read with Open CASCADE Technology, Copyright (c) OPEN CASCADE SAS, under the GNU LGPL 2.1 with an exception.\n";
    NSMutableAttributedString *credits = [[NSMutableAttributedString alloc] initWithString:text attributes:style];
    NSMutableDictionary *link = [style mutableCopy];
    link[NSLinkAttributeName] = [NSURL URLWithString:@"https://github.com/furkansariboga/cad-quick-look"];
    NSMutableDictionary *licenses = [style mutableCopy];
    licenses[NSLinkAttributeName] = [self licenseFolder];
    [credits appendAttributedString:[[NSAttributedString alloc] initWithString:@"Show all licenses" attributes:licenses]];
    [credits appendAttributedString:[[NSAttributedString alloc] initWithString:@"\n\n" attributes:style]];
    [credits appendAttributedString:[[NSAttributedString alloc] initWithString:@"github.com/furkansariboga/cad-quick-look" attributes:link]];
    [NSApp activateIgnoringOtherApps:YES];
    [NSApp orderFrontStandardAboutPanelWithOptions:@{NSAboutPanelOptionCredits : credits, NSAboutPanelOptionVersion : @""}];
}

- (NSURL *)licenseFolder { return [NSBundle.mainBundle.resourceURL URLByAppendingPathComponent:@"Licenses" isDirectory:YES]; }
- (void)showLicenses:(id)sender { [NSWorkspace.sharedWorkspace openURL:[self licenseFolder]]; }

- (void)openSettings:(id)sender {
    NSString *address = @"x-apple.systempreferences:com.apple.ExtensionsPreferences";
    if (@available(macOS 13, *)) address = @"x-apple.systempreferences:com.apple.LoginItems-Settings.extension";
    [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:address]];
}

@end

static NSMenu *makeMenu(void) {
    NSMenu *bar = [[NSMenu alloc] init];
    NSMenu * (^add)(NSString *) = ^(NSString *title) {
        NSMenuItem *item = [bar addItemWithTitle:title action:nil keyEquivalent:@""];
        item.submenu = [[NSMenu alloc] initWithTitle:title];
        return item.submenu;
    };
    NSMenu *app = add(@"CAD Quick Look");
    [app addItemWithTitle:@"About CAD Quick Look" action:@selector(showAbout:) keyEquivalent:@""];
    [app addItemWithTitle:@"Show Licenses" action:@selector(showLicenses:) keyEquivalent:@""];
    [app addItemWithTitle:@"Quick Look Setup…" action:@selector(showWelcome:) keyEquivalent:@","];
    [app addItem:NSMenuItem.separatorItem];
    [app addItemWithTitle:@"Hide CAD Quick Look" action:@selector(hide:) keyEquivalent:@"h"];
    [app addItemWithTitle:@"Quit CAD Quick Look" action:@selector(terminate:) keyEquivalent:@"q"];
    NSMenu *file = add(@"File");
    [file addItemWithTitle:@"Open…" action:@selector(openDocument:) keyEquivalent:@"o"];
    [file addItemWithTitle:@"Close" action:@selector(performClose:) keyEquivalent:@"w"];
    NSMenu *window = add(@"Window");
    [window addItemWithTitle:@"Minimize" action:@selector(performMiniaturize:) keyEquivalent:@"m"];
    [window addItemWithTitle:@"Zoom" action:@selector(performZoom:) keyEquivalent:@""];
    NSApp.windowsMenu = window;
    return bar;
}

int main() {
    @autoreleasepool {
        CQLUseReaderService(0);
        NSApplication *app = NSApplication.sharedApplication;
        AppDelegate *delegate = [[AppDelegate alloc] init];
        app.delegate = delegate;
        app.mainMenu = makeMenu();
        [app run];
    }
    return 0;
}
