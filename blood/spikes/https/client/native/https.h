// The C interface between Blood and Apple's networking. No pointer to an object ever crosses it: an exchange is a
// number, and a number that is no longer known is answered with CW_FAILED / CW_E_CANCELLED.
//
// Every exchange has a file descriptor (`fd`) that is readable while `take` has something to give, so Blood waits in
// its own poller and never blocks one of its threads in C, and C never calls into Blood.
//
// The file is compiled twice. The normal build is `cwn_*`. The test kit compiles it again as `cwt_*` with
// CW_TEST_BUILD, which adds the one thing the normal build has no code for: trusting a certificate macOS doesn't.
#pragma once
#include <stddef.h>
#include <stdint.h>

#ifndef CW
#define CW(name) cwn_##name
#endif

/// What `take` found.
enum {
    CW_PENDING = 0,  ///< Nothing yet; wait for `fd`.
    CW_HEAD = 1,     ///< `code` is the status, the bytes are `name\0value\0`..., names in lower case.
    CW_CHUNK = 2,    ///< Bytes of the body.
    CW_DONE = 3,     ///< The end. Repeats.
    CW_FAILED = 4,   ///< `code` says why (CW_E_*); for CW_E_REFUSED `len` is the HTTP status. Repeats.
    CW_TEXT = 5,     ///< A whole text message.
    CW_BINARY = 6,   ///< A whole binary message.
    CW_OPENED = 7,   ///< The WebSocket or the TLS connection is up.
    CW_PONG = 8,     ///< The answer to a ping.
    CW_ADDRESSES = 9, ///< `address\0`..., what a name stands for.
    CW_MORE = 0x100  ///< Added to the kind when the event didn't fit: the next take has more of it.
};

/// Why an exchange failed. Numbers only: Apple's error objects quote the whole address, query included.
enum {
    CW_E_TIMED_OUT = 1,
    CW_E_HOST_NOT_FOUND = 2,
    CW_E_TOO_LARGE = 3,
    CW_E_TOO_MANY_REDIRECTS = 4,
    CW_E_CERT_EXPIRED = 5,
    CW_E_CERT_WRONG_HOST = 6,
    CW_E_CERT_UNTRUSTED = 7,
    CW_E_TLS = 8,
    CW_E_CONNECT = 9,
    CW_E_LOST = 10,
    CW_E_INVALID = 11,
    CW_E_CANCELLED = 12,
    CW_E_REDIRECT_REFUSED = 13,
    CW_E_REFUSED = 14,
    CW_E_NOT_ALLOWED_HERE = 15
};

/// What `send` sends.
enum { CW_SEND_TEXT = 1, CW_SEND_BINARY = 2, CW_SEND_PING = 3, CW_SEND_RAW = 4 };

/// Starts a request. Headers are `name\0value\0`.... `timeout_ms` counts from here to the last byte.
uint64_t CW(http_start)(const uint8_t *url, size_t url_len, const uint8_t *headers, size_t headers_len,
                        const uint8_t *body, size_t body_len, uint32_t has_body, uint64_t timeout_ms,
                        uint64_t max_bytes, uint32_t follow, int32_t *fd);
/// Opens a WebSocket. `timeout_ms` is for the opening alone; `max_bytes` is for one message.
uint64_t CW(ws_start)(const uint8_t *url, size_t url_len, const uint8_t *headers, size_t headers_len,
                      uint64_t timeout_ms, uint64_t max_bytes, int32_t *fd);
/// Opens a TLS connection to exactly `address`, which must be a numeric one, for the server called `name`.
uint64_t CW(pipe_start)(const uint8_t *address, size_t address_len, uint32_t port, const uint8_t *name,
                        size_t name_len, uint64_t timeout_ms, uint64_t max_bytes, int32_t *fd);
/// Looks `host` up.
uint64_t CW(lookup_start)(const uint8_t *host, size_t host_len, uint64_t timeout_ms, int32_t *fd);
/// Queues bytes on a WebSocket or a TLS connection. 0 when `id` can't take them.
int32_t CW(send)(uint64_t id, uint32_t kind, const uint8_t *bytes, size_t len);
/// The next event. One larger than `cap` comes in several takes, all but the last with CW_MORE.
int32_t CW(take)(uint64_t id, uint8_t *buf, size_t cap, uint64_t *len, uint32_t *code);
/// Once this has returned, `take` gives nothing but CW_FAILED / CW_E_CANCELLED.
void CW(cancel)(uint64_t id);
/// Cancels if need be and forgets `id`.
void CW(close)(uint64_t id);
/// Exchanges not yet freed, Apple's calls that came after a cancel (all dropped), and the most bytes one exchange held.
void CW(stats)(uint64_t *live, uint64_t *late, uint64_t *peak);
/// From here on refuse every host but this machine, example.com and the reserved `.invalid`. There is no way back.
void CW(this_machine_only)(void);
#ifdef CW_TEST_BUILD
/// Also trusts what the CA certificate with this SHA-256 fingerprint has signed: dates and names are still checked.
void CW(trust_ca)(const uint8_t *sha256, size_t len);
#endif
