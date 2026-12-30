# Upstream Provenance: `blood-cluster` (Stripped Unary Core)

- **Project:** `blood-clusters` (`/Users/tanner/vitalize/blood-cluster`)
- **License:** MIT (preserved verbatim in `LICENSE`)
- **Pinned Commit SHA:** `45c995c583173b005fa36b573422cdba75f35926`
- **Upstream Size:** 10,548 LOC across 12 modules
- **Vendored Subset:** Unary `MessageStorage` types/contract + `MemoryMessageStorage` duplicate-with-reply semantics + explicit-clock Snowflake helpers (`message_storage.blood`, `core_tests.blood`).

## Stripped Components (Zero Network/DB/Crypto Surface)

1. **Removed external transports & daemons:** `pg` (`PgMessageStorage`, `PgStorage`), `http`, `otel` (`tracing.blood`), `tls`, `PubSubHub` (`pubsub.blood`), `server.blood`, `sharding.blood`, `runner_storage.blood`, `hash_ring.blood`, `schema_binary.blood`, `admin.blood`, `probe_runner.blood`.
2. **Removed streaming reply variants:** Unary-only `PersistedReply.WithExit` (no `Chunk`, no `MSG_KIND_ACK_CHUNK`).
3. **Zero `std.crypto` workspace invariant:** Replaced `std.crypto.sha256` with injected `outside.Hashes.sha256` (backed by Apple CommonCrypto `CC_SHA256`).
4. **Zero implicit clock (`caps: []`):** All time-dependent operations (`unprocessed_messages`, `unprocessed_message_by_id`, `SnowflakeCounter.next`) take explicit `now_ms: i64`.
