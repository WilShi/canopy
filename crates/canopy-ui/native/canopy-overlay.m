// canopy-overlay — draw a transient ring + label on the screen (click-through).
// usage: canopy-overlay X Y [text] [--ms N]
// X/Y are screen points with origin at the top-left of the main screen.
#import <Cocoa/Cocoa.h>

@interface CanopyOverlayView : NSView
@property (nonatomic) CGFloat px;
@property (nonatomic) CGFloat py;
@property (nonatomic, copy) NSString *label;
@end

@implementation CanopyOverlayView
- (BOOL)isOpaque { return NO; }

- (void)drawRect:(NSRect)dirtyRect {
  [[NSColor clearColor] set];
  NSRectFill(self.bounds);

  CGFloat r = 27.0;
  NSRect oval = NSMakeRect(self.px - r, self.py - r, r * 2, r * 2);
  NSBezierPath *glow = [NSBezierPath bezierPathWithOvalInRect:NSInsetRect(oval, -6, -6)];
  [[NSColor colorWithCalibratedRed:0.34 green:0.66 blue:1.0 alpha:0.22] setFill];
  [glow fill];
  NSBezierPath *ring = [NSBezierPath bezierPathWithOvalInRect:oval];
  [[NSColor colorWithCalibratedRed:0.18 green:0.49 blue:0.96 alpha:0.96] setStroke];
  ring.lineWidth = 4.0;
  [ring stroke];
  NSBezierPath *dot = [NSBezierPath bezierPathWithOvalInRect:NSMakeRect(self.px - 3, self.py - 3, 6, 6)];
  [[NSColor colorWithCalibratedRed:0.18 green:0.49 blue:0.96 alpha:0.96] setFill];
  [dot fill];

  if (self.label.length > 0) {
    NSDictionary *attrs = @{
      NSFontAttributeName: [NSFont systemFontOfSize:13 weight:NSFontWeightSemibold],
      NSForegroundColorAttributeName: [NSColor whiteColor]
    };
    NSSize ts = [self.label sizeWithAttributes:attrs];
    CGFloat bx = self.px + r + 10;
    CGFloat by = self.py - ts.height / 2 - 5;
    if (bx + ts.width + 16 > self.bounds.size.width) bx = self.px - r - ts.width - 20;
    if (by < 4) by = 4;
    if (by + ts.height + 10 > self.bounds.size.height) by = self.bounds.size.height - ts.height - 14;
    NSRect box = NSMakeRect(bx, by, ts.width + 16, ts.height + 10);
    NSBezierPath *bg = [NSBezierPath bezierPathWithRoundedRect:box xRadius:8 yRadius:8];
    [[NSColor colorWithCalibratedRed:0.09 green:0.08 blue:0.06 alpha:0.93] setFill];
    [bg fill];
    [self.label drawAtPoint:NSMakePoint(bx + 8, by + 5) withAttributes:attrs];
  }
}
@end

int main(int argc, const char *argv[]) {
  @autoreleasepool {
    if (argc < 3) {
      fprintf(stderr, "usage: canopy-overlay X Y [text] [--ms N]\n");
      return 2;
    }
    CGFloat x = atof(argv[1]);
    CGFloat y = atof(argv[2]);
    NSString *label = @"";
    int ms = 1600;
    for (int i = 3; i < argc; i++) {
      if (strcmp(argv[i], "--ms") == 0 && i + 1 < argc) { ms = atoi(argv[++i]); continue; }
      if (i == 3) label = [NSString stringWithUTF8String:argv[i]];
    }
    NSApplication *app = [NSApplication sharedApplication];
    [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
    NSScreen *scr = [NSScreen mainScreen];
    NSRect sf = scr.frame;
    NSWindow *w = [[NSWindow alloc] initWithContentRect:sf
                                               styleMask:NSWindowStyleMaskBorderless
                                                 backing:NSBackingStoreBuffered
                                                   defer:NO];
    w.opaque = NO;
    w.backgroundColor = [NSColor clearColor];
    w.hasShadow = NO;
    w.ignoresMouseEvents = YES;
    w.level = NSScreenSaverWindowLevel;
    w.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces |
                           NSWindowCollectionBehaviorStationary;
    CanopyOverlayView *v = [[CanopyOverlayView alloc] initWithFrame:NSMakeRect(0, 0, sf.size.width, sf.size.height)];
    v.px = x;
    v.py = sf.size.height - y;      // top-left screen coords -> bottom-left view coords
    v.label = label;
    w.contentView = v;
    [w orderFrontRegardless];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(ms * NSEC_PER_MSEC)),
                   dispatch_get_main_queue(), ^{ [NSApp terminate:nil]; });
    [app run];
  }
  return 0;
}
