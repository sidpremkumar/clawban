// The test's own clock, for recess_tests.m and seam_tests.m: the window's layers stand still from before a motion begins, so it begins at that
// moment and is looked at where the test says, however few frames a busy Mac gives the program. `let_go` gives them the real time again, and
// the motion ends. Included after the test's `g_win` and `run`.
static const double STILL_AT = 1000;
// Up to this long in real time, for what is seen to take the clock's new time, and for what is left to be gone once it goes on.
static const double REST = 20;
static CALayer *root(void) { return g_win.contentView.layer; }
// Whether what is seen took that time: on a busy Mac that may come late, and after REST the program couldn't look.
static bool at(double seconds) {
    double want = STILL_AT + seconds;
    [CATransaction begin], [CATransaction setDisableActions:YES], root().speed = 0, root().timeOffset = want, [CATransaction commit], [CATransaction flush];
    for (double end = CACurrentMediaTime() + REST; CACurrentMediaTime() < end;) {
        run(0.001);
        CALayer *seen = root().presentationLayer;
        if (seen && seen.speed == 0 && fabs(seen.timeOffset - want) < 1e-6) return true;
    }
    return false;
}
static void let_go(void) { [CATransaction begin], [CATransaction setDisableActions:YES], root().speed = 1, root().timeOffset = 0, [CATransaction commit], [CATransaction flush]; }
