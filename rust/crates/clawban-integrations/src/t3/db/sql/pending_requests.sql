-- T3ThreadState.snapshot (pendingRequestsSQL)
SELECT count(*) FROM orchestration_v2_projection_runtime_requests WHERE thread_id = ?1 AND status = 'pending'
