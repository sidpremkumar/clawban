# A data folder of the update lab's own, with made-up boards in it. Sourced by update-lab.sh.
#
# Without it the lab app, like every development build, works in ~/Library/Application Support/Clawban-RuneDev.
#
#   lab_data_seed <folder>             start the folder again with the made-up boards
#   lab_data_use <folder> <app>        make <app> work in it, however it is opened. Before the app is signed
#   lab_data_check <folder> [pid]...   fail unless the boards are all there, and one of these processes has them open

lab_data_boards() {
  cat <<'JSON'
{
  "schema": 3,
  "minor": 0,
  "sections": [{"id": "0B000000-0000-4000-8000-000000000001", "name": "Lab", "sortOrder": 1}],
  "boards": [
    {
      "id": "0A000000-0000-4000-8000-000000000001",
      "name": "Garden app",
      "sectionID": "0B000000-0000-4000-8000-000000000001",
      "createdAt": "2026-01-13T12:26:40Z",
      "columns": [
        {"id": "0C000000-0000-4000-8000-000000000001", "name": "To Do", "role": "todo", "hidden": false},
        {"id": "0C000000-0000-4000-8000-000000000002", "name": "Doing", "role": "inProgress", "hidden": false}
      ]
    }
  ],
  "cards": [
    {
      "id": "0D000000-0000-4000-8000-000000000001",
      "boardID": "0A000000-0000-4000-8000-000000000001",
      "columnID": "0C000000-0000-4000-8000-000000000001",
      "title": "Watering timer",
      "notes": "Remind people to water.\n\n- [ ] Skip rainy days 🌧",
      "priority": 2,
      "labels": ["app"],
      "sortOrder": 0,
      "createdAt": "2026-01-13T12:26:40Z",
      "updatedAt": "2026-01-13T12:26:40Z"
    },
    {
      "id": "0D000000-0000-4000-8000-000000000002",
      "boardID": "0A000000-0000-4000-8000-000000000001",
      "columnID": "0C000000-0000-4000-8000-000000000002",
      "title": "Say when to pick",
      "notes": "",
      "priority": 0,
      "labels": [],
      "sortOrder": 0,
      "createdAt": "2026-01-13T12:26:40Z",
      "updatedAt": "2026-01-13T12:26:40Z"
    }
  ],
  "missions": {},
  "linearSync": {}
}
JSON
}

lab_data_seed() {
  rm -rf "$1"
  mkdir -p -m 700 "$1"
  lab_data_boards >"$1/workspace.json"
}

# In the bundle, because Sparkle opens the app it installed without anything of ours in the environment.
lab_data_use() {
  plutil -insert LSEnvironment -dictionary "$2/Contents/Info.plist"
  plutil -insert LSEnvironment.CLAWBAN_HOME -string "$1" "$2/Contents/Info.plist"
}

lab_data_check() {
  local folder=$1 n=0 copy
  shift
  # The app writes mcp.json once it has the boards open. A folder whose boards it can't read gets none.
  while [ $# -gt 0 ] && ! printf '%s\n' "$@" | grep -qx "$(/usr/bin/jq -r .pid "$folder/mcp.json" 2>/dev/null || echo none)"; do
    n=$((n + 1))
    [ $n -lt 100 ] || { echo "error: the app ($*) doesn't have the boards in $folder open" >&2; return 1; }
    sleep 0.1
  done
  for copy in "$folder"/workspace.*-*; do
    [ ! -e "$copy" ] || { echo "error: the app put the boards aside as $copy" >&2; return 1; }
  done
  diff <(lab_data_boards | /usr/bin/jq -S .) <(/usr/bin/jq -S . "$folder/workspace.json") >&2 ||
    { echo "error: the boards in $folder changed (< before, > now)" >&2; return 1; }
}
