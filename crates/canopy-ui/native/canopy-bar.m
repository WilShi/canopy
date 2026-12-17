// canopy-bar.m — the compact Canopy floating bar (AppKit + WKWebView).
//
// A 560pt wide, bottom-centred, borderless, always-on-top NSPanel that hosts
// http://127.0.0.1:PORT/bar. It grows upward as the page asks (WKNavigation
// postMessage -> "size"), can be toggled with ⌃⌥Space, and has a menu-bar item,
// a Dock icon with an app menu (⌘, Settings, ⌘Q Quit).
//
// Build:  bash scripts/build_bar.sh
// Run:    canopy ui            (spawns this helper automatically)

#import <Cocoa/Cocoa.h>
#import <WebKit/WebKit.h>
#import <Carbon/Carbon.h>

@interface BarPanel : NSPanel
@end
@implementation BarPanel
- (BOOL)canBecomeKeyWindow { return YES; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

// Without this, the first click on an inactive panel only activates it and is
// swallowed: the user has to click Deny/Approve/Stop twice. Accepting the first
// mouse is what a floating palette should do.
@interface BarWebView : WKWebView
@end
@implementation BarWebView
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
@end

@interface AppDelegate : NSObject <NSApplicationDelegate, WKScriptMessageHandler, WKNavigationDelegate>
@property (strong) BarPanel *panel;
@property (strong) WKWebView *web;
@property (strong) NSStatusItem *statusItem;
@property (assign) CGFloat bottomY;
@property (copy) NSString *baseURL;
- (void)showBar;
- (void)toggleBar;
- (void)startVoice;
- (void)openSettings;
@end

static AppDelegate *gApp = nil;
static EventHotKeyRef gHotKeyRef = NULL;
static EventHotKeyRef gHotKeyRef2 = NULL;

static OSStatus hotKeyHandler(EventHandlerCallRef ref, EventRef ev, void *ud) {
    EventHotKeyID hk = { 0, 0 };
    GetEventParameter(ev, kEventParamDirectObject, typeEventHotKeyID, NULL, sizeof(hk), NULL, &hk);
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!gApp) return;
        if (hk.id == 2) [gApp startVoice]; else [gApp toggleBar];
    });
    return noErr;
}


// The Canopy mark: a cyan→indigo→violet tile with three arcs and a node.
// template=YES draws the glyph in black so the menu bar can tint it.
static NSImage *canopyMark(CGFloat size, BOOL template) {
    NSImage *img = [[NSImage alloc] initWithSize:NSMakeSize(size, size)];
    [img lockFocus];
    NSRect r = NSMakeRect(0, 0, size, size);
    CGFloat u = size / 64.0;
    if (!template) {
        NSBezierPath *bg = [NSBezierPath bezierPathWithRoundedRect:r xRadius:size * 0.28 yRadius:size * 0.28];
        [[NSColor colorWithSRGBRed:0.09 green:0.082 blue:0.059 alpha:1.0] setFill];
        [bg fill];
    }
    NSColor *fg = template ? [NSColor blackColor]
                           : [NSColor colorWithSRGBRed:0.984 green:0.976 blue:0.953 alpha:1.0];
    [fg set];
    NSBezierPath *a1 = [NSBezierPath bezierPath];
    [a1 moveToPoint:NSMakePoint(14 * u, 24 * u)];
    [a1 curveToPoint:NSMakePoint(32 * u, 49 * u) controlPoint1:NSMakePoint(14 * u, 38 * u) controlPoint2:NSMakePoint(24 * u, 49 * u)];
    [a1 curveToPoint:NSMakePoint(50 * u, 24 * u) controlPoint1:NSMakePoint(40 * u, 49 * u) controlPoint2:NSMakePoint(50 * u, 38 * u)];
    [a1 setLineWidth:5.2 * u];
    [a1 setLineCapStyle:NSLineCapStyleRound];
    [a1 stroke];
    NSBezierPath *a2 = [NSBezierPath bezierPath];
    [a2 moveToPoint:NSMakePoint(22 * u, 17 * u)];
    [a2 curveToPoint:NSMakePoint(32 * u, 32 * u) controlPoint1:NSMakePoint(22 * u, 26 * u) controlPoint2:NSMakePoint(27 * u, 32 * u)];
    [a2 curveToPoint:NSMakePoint(42 * u, 17 * u) controlPoint1:NSMakePoint(37 * u, 32 * u) controlPoint2:NSMakePoint(42 * u, 26 * u)];
    [a2 setLineWidth:5.2 * u];
    [a2 setLineCapStyle:NSLineCapStyleRound];
    [a2 stroke];
    NSColor *dotc = template ? [NSColor blackColor]
                             : [NSColor colorWithSRGBRed:0.337 green:0.659 blue:1.0 alpha:1.0];
    [dotc set];
    NSBezierPath *dot = [NSBezierPath bezierPathWithOvalInRect:NSMakeRect(28 * u, 8 * u, 8 * u, 8 * u)];
    [dot fill];
    [img unlockFocus];
    img.template = template;
    return img;
}

@implementation AppDelegate

- (void)applicationDidFinishLaunching:(NSNotification *)n {
    gApp = self;
    [self buildMainMenu];
    [self buildStatusItem];
    [self buildPanel];
    [self installHotKey];
    [self showBar];
}

- (void)buildMainMenu {
    NSMenu *menubar = [[NSMenu alloc] initWithTitle:@""];
    NSMenuItem *appItem = [[NSMenuItem alloc] initWithTitle:@"Canopy" action:nil keyEquivalent:@""];
    NSMenu *appMenu = [[NSMenu alloc] initWithTitle:@"Canopy"];
    NSMenuItem *settings = [[NSMenuItem alloc] initWithTitle:@"Settings…" action:@selector(openSettings) keyEquivalent:@","];
    settings.target = self;
    [appMenu addItem:settings];
    NSMenuItem *show = [[NSMenuItem alloc] initWithTitle:@"Show Bar" action:@selector(showBar) keyEquivalent:@""];
    show.target = self;
    [appMenu addItem:show];
    NSMenuItem *hide = [[NSMenuItem alloc] initWithTitle:@"Hide Bar" action:@selector(hideBar) keyEquivalent:@"h"];
    hide.target = self;
    [appMenu addItem:hide];
    [appMenu addItem:[NSMenuItem separatorItem]];
    NSMenuItem *q = [[NSMenuItem alloc] initWithTitle:@"Quit Canopy" action:@selector(quitApp) keyEquivalent:@"q"];
    q.target = self;
    [appMenu addItem:q];
    appItem.submenu = appMenu;
    [menubar addItem:appItem];

    // Edit menu: without it AppKit has no key equivalents for ⌘C / ⌘V / ⌘A / ⌘Z
    // inside the WKWebView — the keys just beep. nil targets go down the responder
    // chain to the focused web view.
    NSMenuItem *editItem = [[NSMenuItem alloc] initWithTitle:@"Edit" action:nil keyEquivalent:@""];
    NSMenu *editMenu = [[NSMenu alloc] initWithTitle:@"Edit"];
    [editMenu addItemWithTitle:@"Undo" action:@selector(undo:) keyEquivalent:@"z"];
    NSMenuItem *redo = [editMenu addItemWithTitle:@"Redo" action:@selector(redo:) keyEquivalent:@"z"];
    redo.keyEquivalentModifierMask = NSEventModifierFlagCommand | NSEventModifierFlagShift;
    [editMenu addItem:[NSMenuItem separatorItem]];
    [editMenu addItemWithTitle:@"Cut" action:@selector(cut:) keyEquivalent:@"x"];
    [editMenu addItemWithTitle:@"Copy" action:@selector(copy:) keyEquivalent:@"c"];
    [editMenu addItemWithTitle:@"Paste" action:@selector(paste:) keyEquivalent:@"v"];
    [editMenu addItemWithTitle:@"Select All" action:@selector(selectAll:) keyEquivalent:@"a"];
    editItem.submenu = editMenu;
    [menubar addItem:editItem];

    NSApp.mainMenu = menubar;
}

- (void)buildStatusItem {
    self.statusItem = [[NSStatusBar systemStatusBar] statusItemWithLength:NSSquareStatusItemLength];
    NSImage *mark = canopyMark(18, YES);
    mark.template = YES;
    self.statusItem.button.image = mark;
    self.statusItem.button.toolTip = @"Canopy";
    NSMenu *m = [[NSMenu alloc] init];
    NSMenuItem *settings = [[NSMenuItem alloc] initWithTitle:@"Settings…" action:@selector(openSettings) keyEquivalent:@","];
    settings.target = self;
    [m addItem:settings];
    NSMenuItem *voice = [[NSMenuItem alloc] initWithTitle:@"Voice input  (⌥⇧Space)" action:@selector(startVoice) keyEquivalent:@""];
    voice.target = self;
    [m addItem:voice];
    NSMenuItem *show = [[NSMenuItem alloc] initWithTitle:@"Show Canopy  (⌃⌥Space)" action:@selector(showBar) keyEquivalent:@""];
    show.target = self;
    [m addItem:show];
    NSMenuItem *hide = [[NSMenuItem alloc] initWithTitle:@"Hide Canopy" action:@selector(hideBar) keyEquivalent:@""];
    hide.target = self;
    [m addItem:hide];
    [m addItem:[NSMenuItem separatorItem]];
    NSMenuItem *q = [[NSMenuItem alloc] initWithTitle:@"Quit Canopy" action:@selector(quitApp) keyEquivalent:@"q"];
    q.target = self;
    [m addItem:q];
    self.statusItem.menu = m;
}

- (void)buildPanel {
    WKWebViewConfiguration *cfg = [WKWebViewConfiguration new];
    WKUserContentController *ucc = [WKUserContentController new];
    [ucc addScriptMessageHandler:self name:@"canopy"];
    cfg.userContentController = ucc;

    self.web = [[BarWebView alloc] initWithFrame:NSMakeRect(0, 0, 612, 104) configuration:cfg];
    self.web.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    self.web.navigationDelegate = self;
    @try { [self.web setValue:@NO forKey:@"drawsBackground"]; } @catch (NSException *e) {}
    self.web.underPageBackgroundColor = [NSColor clearColor];

    self.panel = [[BarPanel alloc] initWithContentRect:NSMakeRect(0, 0, 612, 104)
                                              styleMask:NSWindowStyleMaskBorderless
                                                backing:NSBackingStoreBuffered
                                                  defer:NO];
    self.panel.level = NSFloatingWindowLevel;
    self.panel.opaque = NO;
    self.panel.backgroundColor = [NSColor clearColor];
    // No NSWindow shadow: for a transparent borderless window it is a rectangular
    // halo. The card's own CSS shadow (inside the padding) follows the rounded shape.
    self.panel.hasShadow = NO;
    self.panel.hidesOnDeactivate = NO;
    self.panel.movableByWindowBackground = YES;
    self.panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary;
    self.panel.contentView = self.web;

    NSRect vf = NSScreen.mainScreen.visibleFrame;
    CGFloat w = 612.0, h = 104.0;
    CGFloat x = NSMidX(vf) - w / 2.0;
    CGFloat y = vf.origin.y + 24.0;
    self.bottomY = y - 22.0;   // #root has 22px bottom padding: keep the card's bottom edge at +24
    [self.panel setFrame:NSMakeRect(x, y, w, h) display:NO];

    NSString *urlStr = @"http://127.0.0.1:8795/bar";
    NSArray *args = [NSProcessInfo processInfo].arguments;
    if (args.count > 1) urlStr = args[1];
    self.baseURL = [urlStr hasSuffix:@"/bar"] ? [urlStr substringToIndex:urlStr.length - 4] : urlStr;
    [self.web loadRequest:[NSURLRequest requestWithURL:[NSURL URLWithString:urlStr]]];
}

- (void)installHotKey {
    EventTypeSpec et = { kEventClassKeyboard, kEventHotKeyPressed };
    InstallEventHandler(GetApplicationEventTarget(), hotKeyHandler, 1, &et, NULL, NULL);
    EventHotKeyID hkid = { 'CNPY', 1 };
    RegisterEventHotKey(kVK_Space, controlKey | optionKey, hkid, GetApplicationEventTarget(), 0, &gHotKeyRef);
    // ⌥⇧Space — open the bar and start a voice clip (the page's mic button).
    EventHotKeyID hk2 = { 'CNPY', 2 };
    RegisterEventHotKey(kVK_Space, optionKey | shiftKey, hk2, GetApplicationEventTarget(), 0, &gHotKeyRef2);
}

- (void)startVoice {
    [self showBar];
    [self.web evaluateJavaScript:@"window.canopyVoice ? window.canopyVoice() : null" completionHandler:nil];
}

- (void)showBar {
    [self.panel makeKeyAndOrderFront:nil];
    [NSApp activateIgnoringOtherApps:YES];
}
- (void)hideBar { [self.panel orderOut:nil]; }
- (void)toggleBar {
    if (self.panel.isVisible) [self hideBar]; else [self showBar];
}
- (void)openSettings {
    NSString *url = [NSString stringWithFormat:@"%@/settings", self.baseURL ?: @"http://127.0.0.1:8796"];
    [[NSWorkspace sharedWorkspace] openURL:[NSURL URLWithString:url]];
}

- (void)quitApp {
    // Also stop the localhost UI server, then terminate this bar process.
    NSString *s = [NSString stringWithFormat:@"%@/api/quit", self.baseURL ?: @"http://127.0.0.1:8796"];
    NSMutableURLRequest *req = [NSMutableURLRequest requestWithURL:[NSURL URLWithString:s]];
    req.HTTPMethod = @"POST";
    req.timeoutInterval = 0.8;
    [[[NSURLSession sharedSession] dataTaskWithRequest:req completionHandler:^(NSData *d, NSURLResponse *r, NSError *e) {
        dispatch_async(dispatch_get_main_queue(), ^{ [NSApp terminate:nil]; });
    }] resume];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(1.0 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
        [NSApp terminate:nil];
    });
}

- (BOOL)applicationShouldHandleReopen:(NSApplication *)sender hasVisibleWindows:(BOOL)flag {
    [self showBar];
    return YES;
}

- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)sender { return NO; }

// Any way the bar exits (Dock -> Quit, a Quit AppleEvent, ...) should also stop the
// localhost UI server; otherwise canopy-cli stays behind holding the port.
- (void)applicationWillTerminate:(NSNotification *)notification {
    NSString *s = [NSString stringWithFormat:@"%@/api/quit", self.baseURL ?: @"http://127.0.0.1:8796"];
    NSMutableURLRequest *req = [NSMutableURLRequest requestWithURL:[NSURL URLWithString:s]];
    req.HTTPMethod = @"POST";
    req.timeoutInterval = 1.0;
    dispatch_semaphore_t sem = dispatch_semaphore_create(0);
    [[NSURLSession sharedSession]
        dataTaskWithRequest:req
              completionHandler:^(NSData *d, NSURLResponse *r, NSError *e) {
                dispatch_semaphore_signal(sem);
              }];
    dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, (int64_t)(1.5 * NSEC_PER_SEC)));
}

- (void)webView:(WKWebView *)webView didFinishNavigation:(WKNavigation *)navigation {
    [webView evaluateJavaScript:@"document.getElementById('goal').focus();" completionHandler:nil];
}

- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)message {
    if (![message.name isEqualToString:@"canopy"]) return;
    if (![message.body isKindOfClass:[NSDictionary class]]) return;
    NSDictionary *d = (NSDictionary *)message.body;
    NSString *type = d[@"type"];
    if ([type isEqualToString:@"size"]) {
        CGFloat h = [d[@"h"] doubleValue];
        if (h < 40) h = 40;
        if (h > 640) h = 640;
        NSRect f = self.panel.frame;
        if (fabs(f.size.height - h) > 0.5) {
            f.origin.y = self.bottomY;
            f.size.height = h;
            [self.panel setFrame:f display:YES];
        }
    } else if ([type isEqualToString:@"hide"]) {
        [self hideBar];
    } else if ([type isEqualToString:@"quit"]) {
        [self quitApp];
    }
}
@end

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        app.applicationIconImage = canopyMark(256, NO);
        AppDelegate *d = [AppDelegate new];
        app.delegate = d;
        [app run];
    }
    return 0;
}
