-- T3Client.threads, which asked `t3 thread list`: like it, without the threads of subagents.
SELECT thread_id, project_id, payload_json
FROM orchestration_v2_projection_threads
WHERE deleted_at IS NULL AND archived_at IS NULL
  AND json_extract(payload_json, '$.lineage.relationshipToParent') IS NOT 'subagent'
ORDER BY updated_at DESC
