// The C functions `src/native.blood` declares. A Blood `[u8]` arrives as a pointer and a length.
#pragma once
#import <AppKit/AppKit.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

int32_t lab_start(void);
void lab_post(const uint8_t *line, size_t length);
uint64_t lab_next(uint8_t *out, size_t capacity);
uint64_t lab_info(const uint8_t *key, size_t key_length, uint8_t *out, size_t capacity);
uint64_t lab_uptime_ms(void);

void lab_updater_start(uint32_t hands);
void lab_updater_check(void);

int32_t lab_wait_exit(uint32_t pid, uint32_t seconds);
int32_t lab_swap(const uint8_t *a, size_t a_length, const uint8_t *b, size_t b_length);
int32_t lab_open_app(const uint8_t *path, size_t length, bool activate);

// Not called from Blood.
NSString *LabString(const uint8_t *bytes, size_t length);
void LabPost(NSString *line);
