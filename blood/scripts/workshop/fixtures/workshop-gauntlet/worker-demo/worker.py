#!/usr/bin/env python3
"""Synthetic Archetype 4: Background queue worker with ZERO HTTP routes and ZERO browser UI."""
import argparse, json, sys

SYNTHETIC_JOBS = [
    {"job_id": "job_001", "kind": "reconcile_ledger", "batch": 12},
    {"job_id": "job_002", "kind": "compact_metrics", "batch": 4},
]


def run_batch():
    processed = [{"job_id": j["job_id"], "status": "done"} for j in SYNTHETIC_JOBS]
    print(json.dumps({"worker": "synthetic-worker-demo", "http_routes": 0, "processed": processed}), flush=True)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--once", action="store_true")
    p.parse_args()
    run_batch()


if __name__ == "__main__":
    main()
