// The watch of a background run of the YouTube Music probe (scripts/ytm-probe/mac.sh): proof that the person
// using this Mac never saw the probe and never lost the focus to it. Test tool only. From scripts/macos/
// watch-app.m of the redesign, with one rule more: an opaque window is unseen only if, in the system's own
// order of windows, the wallpaper (an opaque window of the whole screen, at the desktop's level) is over it.
//
//   watch-app PATH [--forbid-any]
//
// It follows every process running PATH (a test may start a second one) until stdin closes. Each look asks
// the system, not the app: which app is in front, and every window on screen with its alpha. PATH the front
// app, or a window of its own with any alpha at all, even once: a `violation` line, SIGKILL to its processes
// at once, and to any later one. `ready` is the first line and `done` the last. Exit 0 when nothing was seen,
// 1 on a violation, 2 when the watch could not start.
// --forbid-any counts a transparent window as seen: the watch's own check, with nothing ever shown.
// stdin closes when the runner ends, even by SIGKILL, and then the app goes too: nothing outlives the run.
#import <AppKit/AppKit.h>
#import <libproc.h>
#import <signal.h>

/// Between two looks: under two frames of a 60 Hz screen.
static const double LOOK_EVERY = 0.025;

static char app[PATH_MAX];
static BOOL forbidAny = NO;
static NSString *violation = nil;
static int looks = 0, looksWithWindow = 0, under = 0;
static double longestGap = 0;
static NSMutableSet<NSNumber *> *owners = nil;

static void say(NSDictionary *line) {
    NSData *json = [NSJSONSerialization dataWithJSONObject:line options:NSJSONWritingSortedKeys error:nil];
    fwrite(json.bytes, 1, json.length, stdout);
    fputc('\n', stdout);
    fflush(stdout);
}

static BOOL isApp(pid_t pid) {
    char path[PROC_PIDPATHINFO_MAXSIZE];
    return pid > 0 && proc_pidpath(pid, path, sizeof path) > 0 && strcmp(path, app) == 0;
}

/// `signal` (0: none) to every process running the app; how many there were.
static int signalApp(int signal) {
    static pid_t pids[16384];
    int count = proc_listallpids(pids, sizeof pids), found = 0;
    for (int i = 0; i < count; i++) {
        if (!isApp(pids[i])) continue;
        kill(pids[i], signal);
        found++;
    }
    return found;
}

static int killApp(void) {
    return signalApp(SIGKILL);
}

static void violated(NSString *what) {
    killApp();
    if (violation != nil) return;
    violation = what;
    say(@{@"violation" : what});
}

static void checkFront(NSRunningApplication *front) {
    if (front != nil && isApp(front.processIdentifier)) violated([NSString stringWithFormat:@"the app (pid %d) became the front one", front.processIdentifier]);
}

static void look(void) {
    static NSDate *last = nil;
    if (last != nil) longestGap = MAX(longestGap, -last.timeIntervalSinceNow);
    last = NSDate.date;
    looks++;
    // After a violation nothing of the app runs again, whatever starts it.
    if (violation != nil) {
        killApp();
        return;
    }
    checkFront(NSWorkspace.sharedWorkspace.frontmostApplication);
    checkFront(NSWorkspace.sharedWorkspace.menuBarOwningApplication);
    BOOL had = NO, wallpaper = NO;
    CGRect paper = CGRectZero;
    NSArray<NSDictionary *> *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID));
    for (NSDictionary *window in windows) {
        pid_t pid = [window[(id)kCGWindowOwnerPID] intValue];
        CGRect bounds = CGRectZero;
        CGRectMakeWithDictionaryRepresentation((CFDictionaryRef)window[(id)kCGWindowBounds], &bounds);
        if (!isApp(pid)) {
            // From the front to the back: what comes later is under it.
            BOOL desktop = [window[(id)kCGWindowLayer] intValue] <= CGWindowLevelForKey(kCGDesktopWindowLevelKey) && [window[(id)kCGWindowLayer] intValue] >= CGWindowLevelForKey(kCGDesktopWindowLevelKey) - 1;
            if (desktop && [window[(id)kCGWindowAlpha] doubleValue] == 1 && CGRectContainsRect(bounds, CGDisplayBounds(CGMainDisplayID()))) {
                wallpaper = YES;
                paper = bounds;
            }
            continue;
        }
        had = YES;
        [owners addObject:@(pid)];
        double alpha = [window[(id)kCGWindowAlpha] doubleValue];
        if (alpha > 0 && !forbidAny && wallpaper && CGRectContainsRect(paper, bounds)) {
            under++;
            continue;
        }
        if (alpha > 0 || forbidAny) return violated([NSString stringWithFormat:@"a window of the app (pid %d) was on screen with alpha %g (level %@, %@, wallpaper over it: %d)", pid, alpha, window[(id)kCGWindowLayer], NSStringFromRect(bounds), wallpaper]);
    }
    if (had) looksWithWindow++;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc < 2 || realpath(argv[1], app) == NULL) {
            fprintf(stderr, "usage: watch-app PATH [--forbid-any]\n");
            return 2;
        }
        if (signalApp(0) > 0) {
            fprintf(stderr, "watch-app: %s already runs: the watch would end it with the test's\n", app);
            return 2;
        }
        forbidAny = argc > 2 && strcmp(argv[2], "--forbid-any") == 0;
        owners = [NSMutableSet set];
        // Between two looks too: an activation is told as it happens.
        [NSWorkspace.sharedWorkspace.notificationCenter addObserverForName:NSWorkspaceDidActivateApplicationNotification object:nil queue:nil usingBlock:^(NSNotification *note) {
            checkFront(note.userInfo[NSWorkspaceApplicationKey]);
        }];
        __block BOOL over = NO;
        dispatch_source_t input = dispatch_source_create(DISPATCH_SOURCE_TYPE_READ, STDIN_FILENO, 0, dispatch_get_main_queue());
        dispatch_source_set_event_handler(input, ^{
            char bytes[64];
            if (read(STDIN_FILENO, bytes, sizeof bytes) <= 0) over = YES;
        });
        dispatch_resume(input);
        // Ctrl-C reaches the whole group: the runner answers it, and closes stdin.
        signal(SIGINT, SIG_IGN);
        signal(SIGTERM, SIG_IGN);
        signal(SIGHUP, SIG_IGN);
        signal(SIGPIPE, SIG_IGN);
        // The first looks are slow (the connections to the system open): they come before the app does.
        for (int i = 0; i < 4; i++) look();
        longestGap = 0;
        looks = 0;
        NSTimer *timer = [NSTimer scheduledTimerWithTimeInterval:LOOK_EVERY repeats:YES block:^(NSTimer *_) { look(); }];
        say(@{@"ready" : @(getpid())});
        while (!over) @autoreleasepool { [NSRunLoop.mainRunLoop runMode:NSDefaultRunLoopMode beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.1]]; }
        [timer invalidate];
        for (int i = 0; i < 200 && killApp() > 0; i++) usleep(25000);
        say(@{@"done" : violation ?: @"clean", @"looks" : @(looks), @"looksWithWindow" : @(looksWithWindow), @"looksUnderTheWallpaper" : @(under), @"longestGapMs" : @((int)(longestGap * 1000)), @"processes" : @(owners.count)});
        return violation == nil ? 0 : 1;
    }
}
