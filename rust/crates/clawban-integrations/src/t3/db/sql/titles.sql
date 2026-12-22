-- T3ThreadState.titles, for a JSON list of thread ids.
SELECT thread_id, json_extract(payload_json, '$.title')
FROM orchestration_v2_projection_threads
WHERE thread_id IN (SELECT value FROM json_each(?1)) AND deleted_at IS NULL
