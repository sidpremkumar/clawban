-- T3ThreadState.modelSelection
SELECT json_extract(t.payload_json, '$.modelSelection'),
       json_extract(p.payload_json, '$.nativeMetadata.modelSelection')
FROM orchestration_v2_projection_threads t
LEFT JOIN orchestration_v2_projection_provider_threads p
  ON p.provider_thread_id = t.active_provider_thread_id
WHERE t.thread_id = ?1 AND t.deleted_at IS NULL
