// What `caller.c` found out about a process, kept for as long as the process lives as that program. The caller checked the lengths.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// When a process began: with its number, that is one process and no other.
struct caller_start { int32_t pid; bool is_known; uint64_t sec, usec; };

// How the process with this token is signed and its code in `out`, when that is kept, or -1. `start` is for `caller_keep`.
int32_t caller_kept(const uint8_t *token, const uint8_t *real, size_t length, uint8_t *out, struct caller_start *start);
// Keeps that, unless another process has the number by now.
void caller_keep(const uint8_t *token, const uint8_t *real, size_t length, const uint8_t *hash, int32_t signs, const struct caller_start *start);
