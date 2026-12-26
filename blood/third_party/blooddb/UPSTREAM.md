# Upstream Provenance: BloodDB v0.4.1

- **Project:** BloodDB (`0xkernveil/BloodDB`)
- **License:** MIT (preserved verbatim in `LICENSE`)
- **Tag:** `v0.4.1`
- **Pinned Commit SHA:** `ee6efbc1e8c2784bc5caec01f50ceb5a376678f5`
- **Scope:** Allowed dependency ONLY for `blood/graph/` and `blood/store/` (enforced by `blood/AGENTS.md` and `blood/scripts/facts.py`).

## Local Patches Over `ee6efbc1e8c2784bc5caec01f50ceb5a376678f5`

1. **Library packaging (`package.blood`, `src/main.blood`):**
   - Removed `entry: "blooddb.main"` from `package.blood` and stripped the 15-line `pub fn main()` (`provide { std.sys.Host }`) and CLI entry wrapper (`run`/`HELP`) from `src/main.blood` so `blood check` accepts `blooddb` as a non-entry library package.
2. **Zero `std.crypto` workspace invariant (12 `std.SecureMap` -> `std.Map` mechanical swaps):**
   - Replaced all 12 internal `std.SecureMap<K, V>` in-memory hash tables (`index.blood`, `open2.blood`, `transaction.blood`, `cli2.blood`, `document.blood`, `graph.blood`, `merge.blood`, `merge_json.blood`, `scalar.blood`, `pages.blood`) with `std.Map<K, V>` and removed the `std.crypto.SipKey` hash-table seed parameter across `src/` so zero `std.crypto` references exist anywhere in `blood/`.
3. **Format-2 library facade (`src/facade.blood`):**
   - Added a thin same-package `src/facade.blood` exposing format-2 `--memory` initialization, linear `blooddb.Handle` (`open_v2`/`close_v2`) with persistent FD and exclusive lock, explicit branch-scoped reads/writes/edges/vectors/snapshots, guarded `--if-head --if-source` merge, `repair`, `verify`, and `check_edge_key`.
