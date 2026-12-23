-- T3Unsettled.threadIDs(among:), for a JSON list of thread ids.
SELECT thread_id
FROM orchestration_v2_projection_threads
WHERE thread_id IN (SELECT value FROM json_each(?1)) AND deleted_at IS NULL
  AND json_extract(payload_json, '$.unsettledAt') IS NOT NULL
  AND (json_extract(payload_json, '$.settledAt') IS NULL
       OR json_extract(payload_json, '$.unsettledAt') > json_extract(payload_json, '$.settledAt'))
