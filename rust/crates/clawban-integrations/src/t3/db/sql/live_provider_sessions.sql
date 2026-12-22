-- T3Client.liveProviderSessionIDs
SELECT provider_session_id
FROM orchestration_v2_projection_provider_sessions
WHERE thread_id = ?1 AND status = 'ready'
