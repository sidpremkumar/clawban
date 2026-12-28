-- A small T3 Code database with invented threads, for tests and the Workbench's T3 pane.
-- By hand: sqlite3 sample.sqlite < t3/samples/build-sample-db.sql
-- Only the tables and columns Clawban reads. Threads named "master" are from before captains were called captains.

CREATE TABLE projection_projects (
    project_id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    workspace_root TEXT NOT NULL,
    default_model_selection_json TEXT,
    updated_at TEXT NOT NULL,
    archived_at TEXT,
    deleted_at TEXT
);
CREATE TABLE orchestration_v2_projection_threads (
    thread_id TEXT PRIMARY KEY,
    project_id TEXT,
    active_provider_thread_id TEXT,
    updated_at TEXT,
    archived_at TEXT,
    deleted_at TEXT,
    payload_json TEXT NOT NULL
);
CREATE TABLE orchestration_v2_projection_runs (
    run_id TEXT PRIMARY KEY,
    thread_id TEXT NOT NULL,
    ordinal INTEGER NOT NULL,
    status TEXT NOT NULL,
    completed_at TEXT,
    payload_json TEXT NOT NULL DEFAULT '{}'
);
CREATE TABLE orchestration_v2_projection_messages (
    message_id TEXT PRIMARY KEY,
    payload_json TEXT NOT NULL
);
CREATE TABLE orchestration_v2_projection_turn_items (
    turn_item_id TEXT PRIMARY KEY,
    thread_id TEXT NOT NULL,
    run_id TEXT,
    ordinal INTEGER NOT NULL,
    type TEXT NOT NULL,
    status TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    payload_json TEXT NOT NULL
);
CREATE TABLE orchestration_v2_projection_runtime_requests (
    request_id TEXT PRIMARY KEY,
    thread_id TEXT NOT NULL,
    status TEXT NOT NULL
);
CREATE TABLE orchestration_v2_projection_provider_threads (
    provider_thread_id TEXT PRIMARY KEY,
    thread_id TEXT,
    payload_json TEXT NOT NULL
);
CREATE TABLE orchestration_v2_projection_provider_sessions (
    provider_session_id TEXT PRIMARY KEY,
    thread_id TEXT NOT NULL,
    status TEXT NOT NULL
);
CREATE TABLE orchestration_v2_projection_subagents (
    subagent_id TEXT PRIMARY KEY,
    thread_id TEXT NOT NULL,
    status TEXT NOT NULL,
    started_at TEXT,
    updated_at TEXT NOT NULL,
    payload_json TEXT NOT NULL
);
CREATE TABLE orchestration_v2_projection_provider_turns (
    provider_turn_id TEXT PRIMARY KEY,
    thread_id TEXT NOT NULL,
    completed_at TEXT,
    payload_json TEXT NOT NULL
);

-- Rows

INSERT INTO projection_projects VALUES
    ('project-trailhead', 'Trailhead', '/Users/sample/code/trailhead',
     '{"instanceId":"claudeAgent","model":"claude-opus-5-5","options":[{"id":"effort","value":"high"}]}',
     '2026-12-07T16:55:00.000Z', NULL, NULL),
    ('project-cookbook', 'Cookbook', '/Users/sample/code/cookbook', NULL, '2026-12-06T09:00:00.000Z', NULL, NULL),
    ('project-gone', 'Old site', '/Users/sample/code/old-site', NULL, '2026-05-01T09:00:00.000Z', NULL,
     '2026-06-01T09:00:00.000Z');

INSERT INTO orchestration_v2_projection_threads VALUES
    -- Waits for the user to answer a question.
    ('thread-maps', 'project-trailhead', 'provider-maps', '2026-12-07T17:02:00.000Z', NULL, NULL,
     '{"title":"[🦞 Trailhead] Add offline maps","branch":"sample/offline-maps","worktreePath":"/Users/sample/code/trailhead-offline-maps","updatedAt":"2026-12-07T17:02:00.000Z","modelSelection":{"instanceId":"claudeAgent","model":"claude-opus-5-5","options":[{"id":"effort","value":"high"}]},"pullRequests":[]}'),
    -- Runs, with a message queued behind the turn and a subagent.
    ('thread-elevation', 'project-trailhead', 'provider-elevation', '2026-12-07T17:04:30.000Z', NULL, NULL,
     '{"title":"[🦞 Trailhead] Draw the elevation profile","branch":"sample/elevation","worktreePath":"/Users/sample/code/trailhead-elevation","updatedAt":"2026-12-07T17:04:30.000Z","modelSelection":{"instanceId":"claudeAgent","model":"claude-sonnet-5-5"},"pullRequests":[]}'),
    -- Finished, and watches its pull request.
    ('thread-sharing', 'project-trailhead', NULL, '2026-12-07T16:40:00.000Z', NULL, NULL,
     '{"title":"[🦞 Trailhead] Share a trip by link","branch":"sample/share-trip","updatedAt":"2026-12-07T16:40:00.000Z","lastVisitedAt":"2026-12-07T16:00:00.000Z","pullRequests":[{"number":42,"url":"https://github.com/example/trailhead/pull/42","repository":"example/trailhead","watch":{"state":"active"},"snapshot":{"state":"open"}},{"number":40,"url":"https://github.com/example/trailhead/pull/40","repository":"example/trailhead","source":"stack-dismissed","snapshot":{"state":"open"}}]}'),
    -- Failed.
    ('thread-import', 'project-cookbook', NULL, '2026-12-07T15:10:00.000Z', NULL, NULL,
     '{"title":"[🦞 Cookbook] Import recipes from a page","branch":"sample/import","updatedAt":"2026-12-07T15:10:00.000Z","pullRequests":[]}'),
    -- Wait for an approval, a secret and a link.
    ('thread-cleanup', 'project-cookbook', NULL, '2026-12-07T14:30:00.000Z', NULL, NULL,
     '{"title":"[🦞 Cookbook] Clear out old photos","branch":"sample/cleanup","updatedAt":"2026-12-07T14:30:00.000Z","pullRequests":[]}'),
    ('thread-weather', 'project-trailhead', NULL, '2026-12-07T13:20:00.000Z', NULL, NULL,
     '{"title":"[🦞 Trailhead] Show the weather on a trip","branch":"sample/weather","updatedAt":"2026-12-07T13:20:00.000Z","pullRequests":[]}'),
    -- Captains, by each of the names they had.
    ('thread-captain', 'project-trailhead', 'provider-captain', '2026-12-07T16:58:00.000Z', NULL, NULL,
     '{"title":"[👑 master]: Trailhead","branch":null,"updatedAt":"2026-12-07T16:58:00.000Z","pullRequests":[]}'),
    ('thread-captain-cookbook', 'project-cookbook', NULL, '2026-12-05T10:00:00.000Z', NULL, NULL,
     '{"title":"Clawban master: Cookbook","updatedAt":"2026-12-05T10:00:00.000Z","settledOverride":"settled","settledAt":"2026-12-05T10:05:00.000Z","pullRequests":[]}'),
    ('thread-captain-garden', 'project-cookbook', NULL, '2026-12-04T10:00:00.000Z', NULL, NULL,
     '{"title":"master: Herb garden","updatedAt":"2026-12-04T10:00:00.000Z","settledAt":"2026-12-04T10:05:00.000Z","unsettledAt":"2026-12-04T11:00:00.000Z","pullRequests":[]}'),
    -- Never listed: a subagent's, an archived and a deleted one.
    ('thread-subagent', 'project-trailhead', NULL, '2026-12-07T17:04:00.000Z', NULL, NULL,
     '{"title":"Find a charting library","updatedAt":"2026-12-07T17:04:00.000Z","lineage":{"parentThreadId":"thread-elevation","relationshipToParent":"subagent"}}'),
    ('thread-archived', 'project-trailhead', NULL, '2026-11-01T10:00:00.000Z', '2026-11-02T10:00:00.000Z', NULL,
     '{"title":"Pick a name","updatedAt":"2026-11-01T10:00:00.000Z"}'),
    ('thread-deleted', 'project-trailhead', NULL, '2026-11-01T10:00:00.000Z', NULL, '2026-11-02T10:00:00.000Z',
     '{"title":"Try a dark map","updatedAt":"2026-11-01T10:00:00.000Z"}');

INSERT INTO orchestration_v2_projection_runs VALUES
    ('run-maps-1', 'thread-maps', 1, 'waiting', NULL,
     '{"startedAt":"2026-12-07T16:50:00.000Z","userMessageId":"message-maps-1"}'),
    ('run-elevation-1', 'thread-elevation', 1, 'running', NULL,
     '{"startedAt":"2026-12-07T17:00:00.000Z","userMessageId":"message-elevation-1"}'),
    ('run-elevation-2', 'thread-elevation', 2, 'queued', NULL,
     '{"queuePosition":1,"userMessageId":"message-elevation-2"}'),
    ('run-sharing-1', 'thread-sharing', 1, 'completed', '2026-12-07T16:40:00.000Z',
     '{"startedAt":"2026-12-07T16:10:00.000Z"}'),
    ('run-import-1', 'thread-import', 1, 'failed', '2026-12-07T15:10:00.000Z', '{"startedAt":"2026-12-07T15:09:00.000Z"}'),
    ('run-cleanup-1', 'thread-cleanup', 1, 'waiting', NULL, '{"startedAt":"2026-12-07T14:20:00.000Z"}'),
    ('run-weather-1', 'thread-weather', 1, 'running', NULL, '{"startedAt":"2026-12-07T13:10:00.000Z"}'),
    ('run-captain-1', 'thread-captain', 1, 'completed', '2026-12-07T16:58:00.000Z',
     '{"startedAt":"2026-12-07T16:56:00.000Z"}'),
    ('run-captain-cookbook-1', 'thread-captain-cookbook', 1, 'completed', '2026-12-05T10:00:00.000Z',
     '{"startedAt":"2026-12-05T09:50:00.000Z"}'),
    ('run-captain-garden-1', 'thread-captain-garden', 1, 'interrupted', '2026-12-04T10:00:00.000Z',
     '{"startedAt":"2026-12-04T09:50:00.000Z"}'),
    ('run-subagent-1', 'thread-subagent', 1, 'running', NULL, '{"startedAt":"2026-12-07T17:03:00.000Z"}');

INSERT INTO orchestration_v2_projection_messages VALUES
    ('message-maps-1', '{"text":"Let people download a map before a trip."}'),
    ('message-elevation-1', '{"text":"Draw the elevation profile under the map."}'),
    ('message-elevation-2', '{"text":"[Master] Use metres everywhere; the unit setting comes later."}');

INSERT INTO orchestration_v2_projection_turn_items VALUES
    ('item-maps-1', 'thread-maps', 'run-maps-1', 1, 'user_message', 'completed', '2026-12-07T16:50:00.000Z',
     '{"createdBy":"agent","messageId":"message-maps-1","text":"Let people download a map before a trip, so it works without a signal."}'),
    ('item-maps-2', 'thread-maps', 'run-maps-1', 2, 'user_message', 'completed', '2026-12-07T16:51:00.000Z',
     '{"createdBy":"user","text":"Something like this sketch.","attachments":[{"type":"image","id":"sample-sketch","name":"sketch.png","mimeType":"image/png"}]}'),
    ('item-maps-3', 'thread-maps', 'run-maps-1', 3, 'reasoning', 'completed', '2026-12-07T16:52:00.000Z',
     '{"text":"The tiles come from one place, so caching can live there."}'),
    ('item-maps-4', 'thread-maps', 'run-maps-1', 4, 'command_execution', 'completed', '2026-12-07T16:53:00.000Z',
     '{"input":"rg -l TileSource src","output":"src/map/tiles.ts\nsrc/map/view.ts\n"}'),
    ('item-maps-5', 'thread-maps', 'run-maps-1', 5, 'file_change', 'completed', '2026-12-07T16:56:00.000Z',
     '{"fileName":"src/map/tile_cache.ts","diffStr":"--- /dev/null\n+++ b/src/map/tile_cache.ts\n@@ -0,0 +1,2 @@\n+export class TileCache {\n+}\n"}'),
    ('item-maps-6', 'thread-maps', 'run-maps-1', 6, 'dynamic_tool', 'failed', '2026-12-07T16:58:00.000Z',
     '{"toolName":"mcp__sample__run_tests","input":{"suite":"map"},"output":"1 of 12 tests failed: expected 4 tiles, got 3"}'),
    ('item-maps-7', 'thread-maps', 'run-maps-1', 7, 'assistant_message', 'completed', '2026-12-07T17:01:00.000Z',
     '{"text":"The cache works for one map. Before I build the download screen I need to know how much it may keep."}'),
    ('item-maps-8', 'thread-maps', 'run-maps-1', 8, 'user_input_request', 'waiting', '2026-12-07T17:02:00.000Z',
     '{"requestId":"request-maps-1","questions":[{"id":"limit","header":"Storage limit","question":"How much space may offline maps use?","multiSelect":false,"options":[{"label":"500 MB","description":"About ten day trips"},{"label":"2 GB","description":"A whole region"},{"label":"No limit","description":"No limit"}]},{"id":"when","header":"When","question":"When may it download?","multiSelect":true,"options":[{"label":"On Wi-Fi"},{"label":"While charging"}]}]}'),
    ('item-elevation-1', 'thread-elevation', 'run-elevation-1', 1, 'user_message', 'completed',
     '2026-12-07T17:00:00.000Z',
     '{"createdBy":"user","messageId":"message-elevation-1","text":"Draw the elevation profile under the map."}'),
    ('item-elevation-2', 'thread-elevation', 'run-elevation-1', 2, 'web_search', 'completed', '2026-12-07T17:01:00.000Z',
     '{"patterns":["smooth line chart accessibility"],"results":[{"title":"Charts people can read","url":"https://example.com/charts"}]}'),
    ('item-elevation-3', 'thread-elevation', 'run-elevation-1', 3, 'assistant_message', 'running',
     '2026-12-07T17:04:30.000Z', '{"text":"I am drawing the profile as one path, so","streaming":true}'),
    ('item-sharing-1', 'thread-sharing', 'run-sharing-1', 1, 'user_message', 'completed', '2026-12-07T16:10:00.000Z',
     '{"createdBy":"agent","text":"Add a link that opens a trip in the browser."}'),
    ('item-sharing-2', 'thread-sharing', 'run-sharing-1', 2, 'assistant_message', 'completed',
     '2026-12-07T16:40:00.000Z', '{"text":"Trips can be shared by link. The pull request is open and I am watching its checks."}'),
    ('item-import-1', 'thread-import', 'run-import-1', 1, 'user_message', 'completed', '2026-12-07T15:09:00.000Z',
     '{"createdBy":"agent","text":"Import a recipe from a web page."}'),
    ('item-import-2', 'thread-import', 'run-import-1', 2, 'error', 'failed', '2026-12-07T15:10:00.000Z',
     '{"title":"Workspace preparation failed","failure":{"class":"workspace","code":"branch_already_exists","message":"branch_already_exists: a branch named sample/import already exists"}}'),
    ('item-cleanup-1', 'thread-cleanup', 'run-cleanup-1', 1, 'approval_request', 'waiting', '2026-12-07T14:30:00.000Z',
     '{"requestId":"request-cleanup-1","requestKind":"command","prompt":"rm -rf build/old-photos","reason":"It deletes files","options":[{"decision":"decline","label":"Decline"},{"decision":"accept","label":"Approve once"}]}'),
    ('item-weather-1', 'thread-weather', 'run-weather-1', 1, 'secret_request', 'waiting', '2026-12-07T13:20:00.000Z',
     '{"label":"Weather API key","reason":"To fetch the forecast","placeholder":"wx_…","url":"https://example.com/keys","secretStatus":"pending"}'),
    ('item-captain-1', 'thread-captain', 'run-captain-1', 1, 'user_message', 'completed', '2026-12-07T16:56:00.000Z',
     '{"createdBy":"agent","text":"You are the **master** of the Trailhead board. Plan the work and hand it to agents."}'),
    ('item-captain-2', 'thread-captain', 'run-captain-1', 2, 'user_message', 'completed', '2026-12-07T16:57:00.000Z',
     '{"createdBy":"agent","text":"[Master] The sharing card is ready for review."}'),
    ('item-captain-3', 'thread-captain', 'run-captain-1', 3, 'assistant_message', 'completed',
     '2026-12-07T16:58:00.000Z', '{"text":"Offline maps is the one that needs you: it asks how much space it may use."}');

INSERT INTO orchestration_v2_projection_runtime_requests VALUES
    ('request-maps-1', 'thread-maps', 'pending'),
    ('request-cleanup-1', 'thread-cleanup', 'pending'),
    ('request-maps-0', 'thread-maps', 'resolved');

INSERT INTO orchestration_v2_projection_provider_threads VALUES
    ('provider-maps', 'thread-maps',
     '{"nativeMetadata":{"modelSelection":{"instanceId":"claudeAgent","model":"claude-opus-5-5"}}}'),
    ('provider-elevation', 'thread-elevation', '{}'),
    ('provider-captain', 'thread-captain',
     '{"pendingBackgroundTasks":[{"taskId":"task-1","kind":"monitor","awaited":false,"description":"Log tail"}]}');

INSERT INTO orchestration_v2_projection_provider_sessions VALUES
    ('session-maps', 'thread-maps', 'ready'),
    ('session-maps-old', 'thread-maps', 'stopped');

INSERT INTO orchestration_v2_projection_subagents VALUES
    ('subagent-1', 'thread-elevation', 'running', '2026-12-07T17:03:00.000Z', '2026-12-07T17:04:00.000Z',
     '{"title":"Find a charting library"}');
