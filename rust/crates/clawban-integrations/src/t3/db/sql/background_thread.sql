-- T3BackgroundWork.label (threadSQL)
SELECT payload_json, active_provider_thread_id
FROM orchestration_v2_projection_threads
WHERE thread_id = ?1 AND deleted_at IS NULL
