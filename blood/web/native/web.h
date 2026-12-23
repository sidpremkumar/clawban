// The C interface between Blood and Apple's networking. No pointer to an object crosses it: an exchange is a number, and
// one that isn't known any more fails as WEB_E_STOPPED. C never calls Blood. It writes to a pipe when there is something to
// take, and Blood waits for that in its own poller, so no thread of Blood's is held and a cancelled task stops at once.
//
// scripts/web compiles web.m a second time, as `webt_*`, with a way to trust a certificate made for the test. This build has
// no code for that.
#pragma once
#include <stddef.h>
#include <stdint.h>

#ifndef WEB
#define WEB(name) web_##name
#endif

/// What `take` found.
enum {
    WEB_PENDING = 0, ///< Nothing yet.
    WEB_HEAD = 1,    ///< `number` is the status, the bytes are `name\0value\0`..., names in small letters.
    WEB_BYTES = 2,   ///< Some of the body.
    WEB_DONE = 3,    ///< The end. Repeats.
    WEB_FAILED = 4,  ///< `number` is one of WEB_E_*. Repeats.
    WEB_OPENED = 5,  ///< The socket is up.
    WEB_TEXT = 6,    ///< A whole message.
    WEB_MORE = 0x100 ///< Added when it didn't fit: the next `take` has more of the same.
};

/// Why there is no answer. Only numbers: Apple's errors quote the whole address.
enum {
    WEB_E_LOST = 1,
    WEB_E_TIMED_OUT = 2,
    WEB_E_NOT_FOUND = 3,
    WEB_E_UNREACHABLE = 4,
    WEB_E_TOO_LARGE = 5,
    WEB_E_REDIRECTS = 6, ///< More than allowed.
    WEB_E_REDIRECT = 7,  ///< To somewhere that isn't allowed.
    WEB_E_EXPIRED = 8,   ///< The certificate; the next two as well.
    WEB_E_WRONG_NAME = 9,
    WEB_E_UNTRUSTED = 10,
    WEB_E_TLS = 11,
    WEB_E_ADDRESS = 12, ///< The address or a header can't be sent.
    WEB_E_STOPPED = 13,
    WEB_E_TOKEN = 14,    ///< The server doesn't take this token for a socket.
    WEB_E_NO_SOCKET = 15 ///< The server answered, but not with a socket.
};

/// Starts a GET, or a POST of `body`. `typed` says that the user typed the address, which may then be plain http anywhere.
/// `timeout_ms` is for everything, up to the last byte. With `redirects` at 0 a redirect is an answer like any other,
/// else they are followed from https to https.
/// 0 when there are no more file descriptors.
uint64_t WEB(ask)(const uint8_t *url, size_t url_len, const uint8_t *headers, size_t headers_len, const uint8_t *body,
                  size_t body_len, uint32_t post, uint32_t typed, uint64_t timeout_ms, uint64_t max_bytes, uint32_t redirects);
/// Opens a WebSocket to `ws://127.0.0.1`. `timeout_ms` is for the opening alone, `max_bytes` for one message.
uint64_t WEB(connect)(const uint8_t *url, size_t url_len, const uint8_t *headers, size_t headers_len, uint64_t timeout_ms,
                      uint64_t max_bytes);
/// Sends a message. 0 when the socket is closed. A failure on the way ends the socket.
int32_t WEB(say)(uint64_t id, const uint8_t *bytes, size_t len);
/// Looks `host` up, once: the bytes are `address\0`...
uint64_t WEB(lookup)(const uint8_t *host, size_t host_len, uint64_t timeout_ms);
/// Sends `request` over TLS to exactly `address`, which must be a number, and brings what the server called `name` says until
/// it hangs up.
uint64_t WEB(pipe)(const uint8_t *address, size_t address_len, uint32_t port, const uint8_t *name, size_t name_len,
                   const uint8_t *request, size_t request_len, uint64_t timeout_ms, uint64_t max_bytes);
/// A file descriptor that can be read while there is something to take, or -1. It is the caller's to `unwatch`, and stays good
/// when somebody else closes the exchange.
int32_t WEB(watch)(uint64_t id);
void WEB(unwatch)(int32_t fd);
int32_t WEB(take)(uint64_t id, uint8_t *buffer, size_t size, uint64_t *len, uint32_t *number);
/// Stops what is still going on and forgets `id`.
void WEB(close)(uint64_t id);
