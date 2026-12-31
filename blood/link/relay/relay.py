#!/usr/bin/env python3
"""
The relay between a phone and a Mac: a blind UDP forwarder. Clawban and BetterRDP speak the same protocol, so one box can serve both.

  register:  0x52 | role (0x01 Mac, 0x02 phone) | 16-byte token
  known      -> 0x52 0xFF
  new source -> 0x52 0xC7 | 16-byte cookie (good once, for 5 s)
  proof:     0x52 | role | token | cookie -> 0x52 0xFF, and from now on this source has the role
  presence:  0x52 0x50 | token -> the same | 0x01 when the Mac is there, else 0x00

Anything else goes to the other role of the same token. The cookie keeps whoever forges a source address from taking a place, and one
place changes hands at most four times in ten seconds.

It can read nothing: all that passes is sealed between the two ends. It needs nothing but Python. docs/relay.md says how to set it up.
"""
import os
import socket
import sys
import time

RENDEZVOUS_PREFIX = 0x52
ROLE_HOST = 0x01
ROLE_CLIENT = 0x02
CHALLENGE_MARKER = 0xC7  # never a valid role
PRESENCE_MARKER = 0x50  # never a valid role
PRESENCE_FRESHNESS_S = 30.0  # host keepalives every 10 s
TOKEN_LENGTH = 16
COOKIE_LENGTH = 16
ACK = bytes([RENDEZVOUS_PREFIX, 0xFF])
MAX_TOKENS = 1024
MAX_CHALLENGES = 1024
COOKIE_LIFETIME_S = 5.0
DISPLACEMENT_WINDOW_S = 10.0
DISPLACEMENT_LIMIT = 4
IDLE_EXPIRY_S = 120.0
SWEEP_EVERY_S = 30.0


def main(port: int) -> None:
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.bind(("0.0.0.0", port))
    # Timeout doubles as the sweep tick when traffic is quiet.
    sock.settimeout(SWEEP_EVERY_S)

    # token -> role -> (addr, last_seen)
    pairs: dict[bytes, dict[int, tuple[tuple[str, int], float]]] = {}
    # addr -> (token, role)
    membership: dict[tuple[str, int], tuple[bytes, int]] = {}
    # addr -> (token, role, cookie, issued_at) — outstanding challenges
    challenges: dict[tuple[str, int], tuple[bytes, int, bytes, float]] = {}
    # token+role -> recent displacement stamps 
    displacements: dict[bytes, list[float]] = {}
    forwarded = 0
    last_sweep = time.monotonic()
    print(f"[relay] listening on UDP :{port} — ^C to stop", flush=True)

    while True:
        try:
            datagram, addr = sock.recvfrom(65535)
        except socket.timeout:
            datagram, addr = None, None
        except ConnectionResetError:
            continue  # ICMP from a dead peer — irrelevant on a connectionless socket

        now = time.monotonic()
        if now - last_sweep >= SWEEP_EVERY_S:
            last_sweep = now
            for token, roles in list(pairs.items()):
                for role, (peer_addr, last_seen) in list(roles.items()):
                    if now - last_seen >= IDLE_EXPIRY_S:
                        membership.pop(peer_addr, None)
                        del roles[role]
                if not roles:
                    del pairs[token]
            challenges = {
                a: c for a, c in challenges.items() if now - c[3] < COOKIE_LIFETIME_S
            }
            if forwarded:
                print(f"[relay] forwarded {forwarded} datagrams", flush=True)

        if datagram is None:
            continue

        # Presence: lets the phone list which paired Macs are online.
        if (
            len(datagram) == 2 + TOKEN_LENGTH
            and datagram[0] == RENDEZVOUS_PREFIX
            and datagram[1] == PRESENCE_MARKER
        ):
            host = pairs.get(datagram[2:], {}).get(ROLE_HOST)
            online = host is not None and now - host[1] < PRESENCE_FRESHNESS_S
            sock.sendto(datagram + bytes([1 if online else 0]), addr)
            continue

        # Rendezvous: (re)register this flow for (token, role).
        if (
            len(datagram) >= 2 + TOKEN_LENGTH
            and datagram[0] == RENDEZVOUS_PREFIX
            and datagram[1] in (ROLE_HOST, ROLE_CLIENT)
        ):
            role = datagram[1]
            token = datagram[2 : 2 + TOKEN_LENGTH]

            # Keepalive fast path: the standing flow refreshing itself —
            # no cookie, no churn (this is most rendezvous traffic).
            current = pairs.get(token, {}).get(role)
            if current and current[0] == addr:
                pairs[token][role] = (addr, now)
                sock.sendto(ACK, addr)
                continue

            # A NEW source must prove return-routability before it may
            # touch the flow table. Bare registration -> challenge.
            proof = (
                datagram[2 + TOKEN_LENGTH : 2 + TOKEN_LENGTH + COOKIE_LENGTH]
                if len(datagram) >= 2 + TOKEN_LENGTH + COOKIE_LENGTH
                else None
            )
            if proof is None:
                if len(challenges) >= MAX_CHALLENGES:
                    # Bounded memory under floods: evict the oldest.
                    oldest = min(challenges.items(), key=lambda kv: kv[1][3])[0]
                    del challenges[oldest]
                cookie = os.urandom(COOKIE_LENGTH)
                challenges[addr] = (token, role, cookie, now)
                sock.sendto(bytes([RENDEZVOUS_PREFIX, CHALLENGE_MARKER]) + cookie, addr)
                continue
            pending = challenges.get(addr)
            if (
                pending is None
                or pending[0] != token
                or pending[1] != role
                or pending[2] != proof
                or now - pending[3] >= COOKIE_LIFETIME_S
            ):
                continue  # forged/replayed/stale proof: silence
            del challenges[addr]  # single-use

            if token not in pairs and len(pairs) >= MAX_TOKENS:
                # A fixed cap can be filled with junk registrations.
                # Evict the stalest never-paired token (real pending peers
                # re-rendezvous within seconds and come right back).
                lonely = [
                    (min(ls for _, ls in roles.values()), t)
                    for t, roles in pairs.items()
                    if len(roles) < 2
                ]
                if not lonely:
                    continue  # all tokens have live pairs: refuse
                _, victim = min(lonely)
                for peer_addr, _ in pairs[victim].values():
                    membership.pop(peer_addr, None)
                del pairs[victim]
            old = pairs.get(token, {}).get(role)
            if old and old[0] != addr:
                # Displacing a LIVE flow is the attack shape —
                # bound it so the legit peer's 1.5 s re-registration always
                # wins a contention.
                key = token + bytes([role])
                recent = [
                    t for t in displacements.get(key, []) if now - t < DISPLACEMENT_WINDOW_S
                ]
                if len(recent) >= DISPLACEMENT_LIMIT:
                    displacements[key] = recent
                    continue  # incumbent stays
                recent.append(now)
                displacements[key] = recent
                membership.pop(old[0], None)  # roam: new flow replaces old
            pairs.setdefault(token, {})[role] = (addr, now)
            membership[addr] = (token, role)
            sock.sendto(ACK, addr)
            print(
                f"[relay] registered role {role} for token {token[:4].hex()}… ({addr[0]}:{addr[1]})",
                flush=True,
            )
            continue

        # Everything else: forward to the counterpart, blind.
        entry = membership.get(addr)
        if entry is None:
            continue  # unknown flow
        token, role = entry
        roles = pairs.get(token)
        if roles is None:
            continue
        roles[role] = (addr, now)
        counterpart = ROLE_CLIENT if role == ROLE_HOST else ROLE_HOST
        peer = roles.get(counterpart)
        if peer is None:
            continue  # not here yet
        forwarded += 1
        sock.sendto(datagram, peer[0])


if __name__ == "__main__":
    main(int(sys.argv[1]) if len(sys.argv) > 1 else 4500)
