-- T3Client.projects
SELECT project_id, title, workspace_root
FROM projection_projects
WHERE deleted_at IS NULL AND archived_at IS NULL
ORDER BY updated_at DESC
