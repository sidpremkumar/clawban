-- T3Unsettled.threadIDs, for every thread.
SELECT thread_id
FROM orchestration_v2_projection_threads
WHERE deleted_at IS NULL AND json_extract(payload_json, '$.unsettledAt') IS NOT NULL
  AND (json_extract(payload_json, '$.settledAt') IS NULL
       OR json_extract(payload_json, '$.unsettledAt') > json_extract(payload_json, '$.settledAt'))
