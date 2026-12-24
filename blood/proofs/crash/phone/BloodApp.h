// What Blood's BloodViewController.m asks for: our generated header, and four functions that main.m puts around it.
#include "crash.h"
uint64_t blood_ios_open(const uint8_t *snapshot, size_t length);
bool blood_ios_close(uint64_t handle);
uint32_t blood_ios_event(uint64_t handle, uint32_t kind, uint32_t mods, int32_t a, int32_t b, uint64_t t_ns, bool reduced, const uint8_t *text, size_t length);
uint64_t blood_ios_snapshot(uint64_t handle, uint8_t *out, size_t room);
