-- T3QueuedRuns.snapshot (the run a steer or an interrupt targets)
SELECT run_id
FROM orchestration_v2_projection_runs
WHERE thread_id = ?1 AND status IN ('preparing', 'starting', 'running', 'waiting')
ORDER BY ordinal DESC
LIMIT 1
