-- InboxActions.latestRun
SELECT r.status, r.completed_at,
       (SELECT MAX(completed_at) FROM orchestration_v2_projection_runs WHERE thread_id = ?1),
       EXISTS (SELECT 1 FROM orchestration_v2_projection_runs
               WHERE thread_id = ?1 AND status IN ('preparing', 'queued', 'starting', 'running', 'waiting'))
FROM orchestration_v2_projection_runs r
WHERE r.thread_id = ?1
ORDER BY r.ordinal DESC
LIMIT 1
