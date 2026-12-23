-- T3QueuedRuns.snapshot (queuedSQL). The text is on the message: a queued run has no turn item until it starts.
-- The last column is "automatic": a delegated task finished, or T3 has something to say.
SELECT r.run_id,
       COALESCE(json_extract(m.payload_json, '$.text'),
                (SELECT json_extract(t.payload_json, '$.text') FROM orchestration_v2_projection_turn_items t
                 WHERE t.thread_id = r.thread_id AND t.type = 'user_message'
                   AND json_extract(t.payload_json, '$.messageId') = json_extract(r.payload_json, '$.userMessageId')
                 LIMIT 1)),
       (json_extract(m.payload_json, '$.notification') IS NOT NULL
        OR json_extract(m.payload_json, '$.delegatedCompletion') IS NOT NULL)
FROM orchestration_v2_projection_runs r
LEFT JOIN orchestration_v2_projection_messages m ON m.message_id = json_extract(r.payload_json, '$.userMessageId')
WHERE r.thread_id = ?1 AND r.status = 'queued'
ORDER BY COALESCE(json_extract(r.payload_json, '$.queuePosition'), 1e9), r.ordinal
