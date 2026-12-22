-- T3TurnItemReader.readSync (stmtLatestRun)
SELECT status FROM orchestration_v2_projection_runs WHERE thread_id = ?1 ORDER BY ordinal DESC LIMIT 1
