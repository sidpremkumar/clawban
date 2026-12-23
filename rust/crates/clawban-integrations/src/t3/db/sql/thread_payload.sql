-- T3ThreadState.snapshot (threadPayloadSQL)
SELECT payload_json FROM orchestration_v2_projection_threads WHERE thread_id = ?1 AND deleted_at IS NULL
