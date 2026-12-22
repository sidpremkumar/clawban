-- T3TurnItemReader.readSync (stmtInitial); the newest ?2 items, oldest first.
SELECT turn_item_id, ordinal, type, status, updated_at, payload_json
FROM (SELECT turn_item_id, ordinal, type, status, updated_at, payload_json
      FROM orchestration_v2_projection_turn_items
      WHERE thread_id = ?1 ORDER BY ordinal DESC LIMIT ?2)
ORDER BY ordinal
