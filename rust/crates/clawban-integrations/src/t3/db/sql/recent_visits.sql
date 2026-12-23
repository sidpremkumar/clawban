-- T3Visits.recent; ?1 is the oldest finish that counts.
SELECT r.thread_id, MAX(r.completed_at), json_extract(t.payload_json, '$.lastVisitedAt')
FROM orchestration_v2_projection_runs r
JOIN orchestration_v2_projection_threads t ON t.thread_id = r.thread_id AND t.deleted_at IS NULL
WHERE r.completed_at > ?1
GROUP BY r.thread_id
