// The client once more, as `cwt_*`, able to trust the CA a test run makes for itself.
#define CW(name) cwt_##name
#define CW_TEST_BUILD
#include "../client/native/https.m"

void cwn_this_machine_only(void);

/// Runs before `main` in every program that links the test kit, so neither client in it can reach the outside by
/// mistake: not with a fake left out, and not through a redirect.
__attribute__((constructor)) static void stayHome(void) {
    cwn_this_machine_only();
    cwt_this_machine_only();
}
