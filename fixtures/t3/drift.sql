-- Makes the sample database one that a later T3 changed: a column Clawban reads is gone, and so is a table.
ALTER TABLE orchestration_v2_projection_runs DROP COLUMN completed_at;
DROP TABLE orchestration_v2_projection_provider_sessions;
