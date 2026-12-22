-- T3ThreadState.snapshot (threadRunsSQL), for a JSON list of thread ids.
-- The last column is "silent": T3 compacted an idle thread, and that went well.
SELECT r.thread_id, r.ordinal, r.status,
       json_extract(r.payload_json, '$.queueHeld'),
       json_extract(r.payload_json, '$.startedAt') IS NOT NULL,
       r.completed_at,
       (r.status != 'failed'
        AND EXISTS (SELECT 1 FROM orchestration_v2_projection_messages m
                    WHERE m.message_id = json_extract(r.payload_json, '$.userMessageId')
                      AND json_extract(m.payload_json, '$.idleCompaction') IS NOT NULL)
        AND NOT EXISTS (SELECT 1 FROM orchestration_v2_projection_turn_items e
                        WHERE e.thread_id = r.thread_id AND e.run_id = r.run_id
                          AND e.type = 'compaction' AND e.status = 'failed'))
FROM orchestration_v2_projection_runs r
WHERE r.thread_id IN (SELECT value FROM json_each(?1))
