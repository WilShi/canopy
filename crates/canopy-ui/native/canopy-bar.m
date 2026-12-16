// canopy-bar.m — the compact Canopy floating bar (AppKit + WKWebView).
//
// A 560pt wide, bottom-centred, borderless, always-on-top NSPanel that hosts
// http://127.0.0.1:PORT/bar. It grows upward as the page asks (WKNavigation
// postMessage -> "size"), can be toggled with ⌃⌥Space, and has a 🌿 menu-bar item.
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
- (void)showBar;
- (void)toggleBar;
- (void)startVoice;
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

@implementation AppDelegate

- (void)applicationDidFinishLaunching:(NSNotification *)n {
    gApp = self;
    [self buildStatusItem];
    [self buildPanel];
    [self installHotKey];
    [self showBar];
}

- (void)buildStatusItem {
    self.statusItem = [[NSStatusBar systemStatusBar] statusItemWithLength:NSSquareStatusItemLength];
    NSImage *leaf = [NSImage imageWithSystemSymbolName:@"leaf.fill" accessibilityDescription:@"Canopy"];
    if (leaf) {
        leaf.template = YES;
        self.statusItem.button.image = leaf;
    } else {
        self.statusItem.button.title = @"🌿";
    }
    NSMenu *m = [[NSMenu alloc] init];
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
    NSMenuItem *q = [[NSMenuItem alloc] initWithTitle:@"Quit Canopy Bar" action:@selector(quitApp) keyEquivalent:@"q"];
    q.target = self;
    [m addItem:q];
    self.statusItem.menu = m;
}

- (void)buildPanel {
    WKWebViewConfiguration *cfg = [WKWebViewConfiguration new];
    WKUserContentController *ucc = [WKUserContentController new];
    [ucc addScriptMessageHandler:self name:@"canopy"];
    cfg.userContentController = ucc;

    self.web = [[BarWebView alloc] initWithFrame:NSMakeRect(0, 0, 560, 56) configuration:cfg];
    self.web.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    self.web.navigationDelegate = self;
    @try { [self.web setValue:@NO forKey:@"drawsBackground"]; } @catch (NSException *e) {}
    self.web.underPageBackgroundColor = [NSColor clearColor];

    self.panel = [[BarPanel alloc] initWithContentRect:NSMakeRect(0, 0, 560, 56)
                                              styleMask:NSWindowStyleMaskBorderless
                                                backing:NSBackingStoreBuffered
                                                  defer:NO];
    self.panel.level = NSFloatingWindowLevel;
    self.panel.opaque = NO;
    self.panel.backgroundColor = [NSColor clearColor];
    self.panel.hasShadow = YES;
    self.panel.hidesOnDeactivate = NO;
    self.panel.movableByWindowBackground = YES;
    self.panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary;
    self.panel.contentView = self.web;

    NSRect vf = NSScreen.mainScreen.visibleFrame;
    CGFloat w = 560.0, h = 56.0;
    CGFloat x = NSMidX(vf) - w / 2.0;
    CGFloat y = vf.origin.y + 24.0;
    self.bottomY = y;
    [self.panel setFrame:NSMakeRect(x, y, w, h) display:NO];

    NSString *urlStr = @"http://127.0.0.1:8795/bar";
    NSArray *args = [NSProcessInfo processInfo].arguments;
    if (args.count > 1) urlStr = args[1];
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
- (void)quitApp { [NSApp terminate:nil]; }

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
    }
}
@end

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        AppDelegate *d = [AppDelegate new];
        app.delegate = d;
        [app run];
    }
    return 0;
}
