-- T3Failures.latest
SELECT r.completed_at,
       json_extract(e.payload_json, '$.title'),
       json_extract(e.payload_json, '$.failure.message'),
       json_extract(e.payload_json, '$.failure.code'),
       json_extract(e.payload_json, '$.failure.class')
FROM (SELECT run_id, status, completed_at FROM orchestration_v2_projection_runs
      WHERE thread_id = ?1 ORDER BY ordinal DESC LIMIT 1) r
LEFT JOIN orchestration_v2_projection_turn_items e
  ON e.thread_id = ?1 AND e.run_id = r.run_id AND e.type = 'error' AND e.status = 'failed'
WHERE r.status = 'failed'
ORDER BY e.updated_at DESC, e.ordinal DESC
LIMIT 1
