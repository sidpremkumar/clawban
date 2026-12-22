-- T3UserMessages.latest
SELECT turn_item_id, json_extract(payload_json, '$.text')
FROM orchestration_v2_projection_turn_items
WHERE thread_id = ?1 AND type = 'user_message' AND json_extract(payload_json, '$.createdBy') = 'user'
ORDER BY ordinal DESC, turn_item_id DESC
LIMIT 1
