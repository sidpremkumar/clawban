-- T3RunSignatures.latest(threadIDs:), for a JSON list of thread ids.
SELECT r.thread_id, r.ordinal, r.status
FROM orchestration_v2_projection_runs r
JOIN (SELECT thread_id, MAX(ordinal) AS latest FROM orchestration_v2_projection_runs
      WHERE thread_id IN (SELECT value FROM json_each(?1)) GROUP BY thread_id) l
  ON l.thread_id = r.thread_id AND l.latest = r.ordinal
