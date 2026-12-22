-- T3BackgroundWork.label (subagentsSQL); one that hasn't moved since ?2 is taken as abandoned.
SELECT json_extract(payload_json, '$.title')
FROM orchestration_v2_projection_subagents
WHERE thread_id = ?1 AND status IN ('running', 'starting', 'queued', 'pending') AND updated_at > ?2
ORDER BY started_at
