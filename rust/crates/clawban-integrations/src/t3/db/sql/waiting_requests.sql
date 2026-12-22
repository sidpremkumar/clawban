-- T3WaitingRequests.requests
SELECT turn_item_id, type, status, payload_json
FROM orchestration_v2_projection_turn_items
WHERE thread_id = ?1
  AND type IN ('user_input_request', 'approval_request', 'secret_request', 'link_request')
  AND status IN ('waiting', 'pending')
ORDER BY ordinal ASC
