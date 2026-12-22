-- T3BackgroundWork.label (allProvidersSQL and activeProviderSQL); ?2 is the active provider thread, or null for all.
SELECT payload_json
FROM orchestration_v2_projection_provider_threads
WHERE thread_id = ?1 AND (?2 IS NULL OR provider_thread_id = ?2)
