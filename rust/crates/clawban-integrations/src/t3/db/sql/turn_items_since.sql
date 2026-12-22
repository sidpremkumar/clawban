-- T3TurnItemReader.readSync (stmtIncremental). `>=`, so a row written in the same millisecond isn't missed.
SELECT turn_item_id, ordinal, type, status, updated_at, payload_json
FROM orchestration_v2_projection_turn_items
WHERE thread_id = ?1 AND updated_at >= ?2
ORDER BY ordinal
