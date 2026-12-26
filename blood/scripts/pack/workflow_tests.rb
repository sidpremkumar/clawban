#!/usr/bin/ruby
# Does what .github/workflows/rune-release.yml, ci.yml and ios.yml say, here, in a made-up repo: which jobs and steps run, in which order, and what is left
# when one fails. At the end, what holds for every workflow there is. The texts of the workflows and of the plan scripts are the real ones. All that they call is a stand-in that only notes that it was called,
# gh among them, so nothing is built, signed or uploaded. Usage: workflow_tests.rb
require "yaml"; require "json"; require "tmpdir"; require "fileutils"; require "open3"
ROOT = File.expand_path("../../..", __dir__)
TEXT, IOS_TEXT = %w[rune-release ios].map { |one| File.read("#{ROOT}/.github/workflows/#{one}.yml") }
FLOW = YAML.load(TEXT)
CI, IOS = %w[ci ios].map { |one| YAML.load_file("#{ROOT}/.github/workflows/#{one}.yml") }
SHA1 = "0123456789ABCDEF0123456789ABCDEF01234567"
NAME = "Apple Development: Mara Muster (ABCDE12345)"
TEAM = "ZZZZZ99999"
# What the look before the check wants to be free, and the one before the release.
NEEDS, AFTER = TEXT.scan(/pack\/space\.sh (\d+)/).map { |one| one[0].to_i * 1_048_576 }
$failed = 0
# What `at_once` is given runs four at a time, and says in this order what came of it.
$all = []
def at_once(&what)
  $all << what
end

def ok(what, right, *more)
  Thread.current[:said] << "#{right ? "ok   " : "FAIL "} #{what}\n"
  return if right
  $failed = 1
  more.each { |one| Thread.current[:said] << one.to_s.gsub(/^/, "        ")[0, 4000] << "\n" }
end

# A stand-in: notes its name and what it was given. With its name in FAIL it fails. One that was given a certificate says it then, as codesign does.
def stand_in(path, name, more = "")
  FileUtils.mkdir_p(File.dirname(path))
  File.write(path, <<~SH)
    #!/bin/bash
    echo "#{name} $*" >>"$CALLS"
    echo "#{name}|$PWD|${TMPDIR:-}|${GH_CONFIG_DIR:-}|$HOME|${GH_TOKEN:-}|$(env | grep -c "a-token")" >>"$CALLS.env"
    case " $FAIL " in *" #{name} "*) case "#{name}" in certificate|trial|signed) knows=1 ;; *) knows="${PACK_SIGN:-}" ;; esac
      [ -z "$knows" ] || echo "#{NAME}: errSec, #{SHA1.downcase} and #{SHA1}" >&2; exit 3 ;; esac
    #{more}
  SH
  File.chmod(0o755, path)
end

# What the check and the beta build. With "tracked" in FAIL git tracks it, so clear.sh leaves it.
BUILDS = 'mkdir -p blood/build/db; echo new >blood/build/db/new; case " $FAIL " in *" tracked "*) git add -f blood/build/db/new ;; esac'

# What a cancelled run left there.
LEFT = "blood/rules/left.blood"

# How space.sh asks for what is free. clear.sh asks too, of the checkout.
LOOKS = %r{^df -Pk blood/}
# What a job does about room before it fetches Blood, as the notes have it.
ROOM = %w[df toolchain]
def room_of(w)
  w.notes.grep(/^toolchain |#{LOOKS}/).map { |one| one[/^\w+/] }
end

# An `if` of a workflow, or a text with ${{ }}. What it doesn't know stops the test.
def value(text, known)
  code = text[/\A\s*\$\{\{(.*)\}\}\s*\z/m, 1] || text
  code = code.gsub(/'[^']*'|\b(?:github|needs|steps|runner|inputs)(?:\.[\w-]+)+/) { |one| (one.start_with?("'") ? one[1..-2] : known.fetch(one) { one.start_with?("steps.", "needs.", "github.event.", "inputs.") ? "" : raise(one) }).dump }
  code = code.gsub("always()", "true").gsub("cancelled()", "false")
  raise "what is #{code}" unless code.gsub(/"(?:[^"\\]|\\.)*"/, "").match?(/\A(?:[\s()!=&|]|true|false)*\z/)
  eval(code) # rubocop:disable Security/Eval
end

class World
  attr_reader :calls, :envs, :log, :jobs, :left, :notes, :signs, :temp, :builds
  def initialize(files: ["blood/mac/main.blood"], message: "Change", newest: "Built from `BASE`", labelled: false, event: "push", ref: "refs/heads/main", fails: "", letters: nil, room: [NEEDS], flow: FLOW, from: "", moved: {}, shallow: false, force: "", sent: nil)
    @moved, @shallow, @force, @sent = moved, shallow, force, sent
    # In /tmp, for the workflow takes no long path. The folder of a dry run has 13 letters more than this one of all runs.
    Dir.mktmpdir("flow", "/private/tmp") { |at| @temp = letters ? "#{at}/#{"x" * (letters - 14 - at.size)}" : "#{at}/temp"; run(File.realpath(at), files, message, newest, labelled, event, ref, fails, room, flow, from) }
  end

  def git(*args)
    Open3.capture2e("git", "-C", @repo, "-c", "user.name=Mara", "-c", "user.email=mara@example.invalid", "-c", "commit.gpgsign=false", *args).then { |out, done| done.success? ? out.strip : raise(out) }
  end


  def run(at, files, message, newest, labelled, event, ref, fails, room, flow, from)
    @at, @repo = at, "#{at}/repo"
    FileUtils.mkdir_p(%W[#{@repo}/scripts #{@repo}/blood/pack #{at}/bin #{at}/home #{@temp}])
    %w[ci-release-plan.sh ci-promote-plan.sh ci-ios-plan.sh].each { |one| FileUtils.cp("#{ROOT}/scripts/#{one}", "#{@repo}/scripts/") }
    stand_in("#{@repo}/blood/pack/certificate.sh", "certificate", "echo #{SHA1}")
    # Some folders of the real one can't be written, so they don't go by themselves.
    stand_in("#{@repo}/blood/pack/toolchain.sh", "toolchain", 'mkdir -p "$1/bin" "$1/shut" && touch "$1/shut/it" && printf "#!/bin/bash\n" >"$1/bin/blood" && chmod 755 "$1/bin/blood" && chmod 555 "$1/shut"')
    stand_in("#{@repo}/blood/scripts/check.sh", "check", "command -v blood >/dev/null || exit 9; #{BUILDS}")
    stand_in("#{@repo}/blood/pack/publish.sh", "publish", 'echo "BLOOD=$BLOOD PACK_SIGN=${PACK_SIGN:-}" >>"$CALLS.sign"; [ ! -e blood/build/pack ] || echo "publish found an old build"; ' + BUILDS)
    stand_in("#{@repo}/blood/pack/promote.sh", "promote")
    # The two that make the iPhone app note where they look for Blood's packages.
    { "blood/ios/app/build.sh" => "iphone", "scripts/testflight.sh" => "upload" }.each do |one, name|
      stand_in("#{@repo}/#{one}", name, 'command -v blood >/dev/null || exit 9; echo "${BLOOD_PACKAGES:-} wait=${NO_WAIT:-}" >>"$CALLS.sign"; echo "TestFlight: sent"; ' + BUILDS)
    end
    stand_in("#{at}/bin/xcodegen", "xcodegen")
    stand_in("#{@repo}/blood/scripts/pack/signtrial/trial.sh", "trial", "echo 'Authority=#{NAME}'; case \" $FAIL \" in *' no-answer '*) echo 'NO ANSWER'; exit 10 ;; *' no-words '*) ;; *) echo 'ANSWER: it loads without the entitlement' ;; esac")
    stand_in("#{@repo}/blood/scripts/pack/signed.sh", "signed", 'echo "note  an engine signed for team $2, by $1"')
    FileUtils.mkdir_p("#{@repo}/blood/scripts/pack"); %w[space.sh clear.sh].each { |one| FileUtils.cp("#{ROOT}/blood/scripts/pack/#{one}", "#{@repo}/blood/scripts/pack/") }
    File.write("#{@repo}/blood/.gitignore", "/build/\n")
    FileUtils.cp("#{ROOT}/blood/scripts/facts.py", "#{@repo}/blood/scripts/"); File.write("#{@repo}/blood/workspace.blood", "Workspace { toolchain: \"1\" }\n")
    # What is free, first and once Blood was checked.
    stand_in("#{at}/bin/df", "df", "free='#{room[0]}'; ! grep -q ^check \"$CALLS\" || free='#{room[-1]}'; printf 'Filesystem 1024-blocks Used Available Capacity Mounted on\\n/dev/disk1 9 9 %s 9%% /\\n' \"$free\"")
    stand_in("#{at}/bin/gh", "gh", <<~'SH')
      jq="" from=""
      for ((i = 1; i <= $#; i++)); do [ "${!i}" != --jq ] || { i=$((i + 1)); jq="${!i}"; }; done
      case "$*" in *releases/latest*) from=latest ;; "pr list"*) from=pulls ;; "release view"*) from=view ;; *releases*) from=releases ;; *) exit 8 ;; esac
      jq -r "$jq" "$CALLS.$from"
    SH
    File.write("#{@repo}/project.yml", "settings:\n  CODE_SIGN_IDENTITY: \"#{NAME}\"\n  DEVELOPMENT_TEAM: #{TEAM}\n")
    @moved.each_key { |one| FileUtils.mkdir_p("#{@repo}/#{File.dirname(one)}"); File.write("#{@repo}/#{one}", "the same\n" * 9) }
    git("init", "-q", "-b", "main"); git("add", "-A"); git("commit", "-qm", "Base")
    base = git("rev-parse", "HEAD")
    files.each { |one| FileUtils.mkdir_p("#{@repo}/#{File.dirname(one)}"); File.write("#{@repo}/#{one}", "changed\n") }
    @moved.each { |one, to| to ? (FileUtils.mkdir_p("#{@repo}/#{File.dirname(to)}"); File.rename("#{@repo}/#{one}", "#{@repo}/#{to}")) : File.delete("#{@repo}/#{one}") }
    git("add", "-A"); git("commit", "-q", "--allow-empty", "-m", message)
    @head = git("rev-parse", "HEAD")
    # The last upload was of this commit, which is a moment old.
    git("tag", "ios-build-1", @sent) if @sent
    # As a checkout without the commit before it.
    File.write("#{@repo}/.git/shallow", "#{@head}\n") if @shallow
    # A cancelled run of another branch left the first there, and the run before the others, of which one isn't Blood's.
    FileUtils.mkdir_p("#{@repo}/blood/rules"); File.write("#{@repo}/#{LEFT}", "")
    ["blood/build/pack/programs", "blood/build/sparkle", "build/other"].each { |one| FileUtils.mkdir_p("#{@repo}/#{one}"); File.write("#{@repo}/#{one}/old", "") }
    calls = "#{at}/calls"
    FileUtils.touch([calls, "#{calls}.env", "#{calls}.sign"])
    release = ->(body) { { tag_name: "v0.1.2", draft: false, html_url: "u", body: body.gsub("BASE", base).gsub("HEAD", @head) } }
    File.write("#{calls}.latest", JSON.dump(release["Promoted at `#{base}`"]))
    File.write("#{calls}.releases", JSON.dump([release[newest]]))
    File.write("#{calls}.view", JSON.dump(tagName: "v0.1.2", url: "u"))
    File.write("#{calls}.pulls", JSON.dump(labelled ? [{ number: 5, title: "It", mergeCommit: { oid: @head } }] : []))
    @github = { "github.event_name" => event, "github.ref" => ref, "github.token" => "a-token", "github.repository" => "o/r", "github.workspace" => @repo, "runner.temp" => @temp,
                "inputs.force" => @force, "github.base_ref" => "some/base", "github.ref_name" => "main", "github.event.pull_request.head.repo.full_name" => from }
    @outer = { "PATH" => "#{at}/bin:/usr/bin:/bin:/usr/sbin:/sbin:#{File.dirname(`which jq`.strip)}", "HOME" => "#{at}/home", "CALLS" => calls, "FAIL" => fails, "RUNNER_TEMP" => @temp,
               "GITHUB_WORKSPACE" => @repo, "GITHUB_REPOSITORY" => "o/r", "GITHUB_SHA" => @head, "GITHUB_EVENT_NAME" => event, "GITHUB_STEP_SUMMARY" => "#{at}/summary" }
    @log, @jobs, @ended = +"", [], {}
    flow["jobs"].each { |name, job| run_job(name, job) }
    @calls = File.readlines(calls, chomp: true).reject { |one| one.start_with?("gh ", "df ") }.map(&:strip)
    @notes = File.readlines(calls, chomp: true)
    @envs = File.readlines("#{calls}.env", chomp: true).map { |one| one.split("|", -1) }
    @signs = File.read("#{calls}.sign").strip
    @left = Dir.children(@temp)
    @builds = [LEFT, "blood/build", "build/other/old"].select { |one| File.exist?("#{@repo}/#{one}") }
  end
  def fill(hash, known)
    (hash || {}).to_h { |key, text| [key, text.to_s.gsub(/\$\{\{(.*?)\}\}/) { value($1, known) }] }
  end


  def run_job(name, job)
    needs = Array(job["needs"])
    return unless needs.all? { |one| @ended.key?(one) && @ended[one] }
    return unless value(job["if"], @github.merge(@given || {}))
    @jobs << name
    known, path, good = @github.merge(@given || {}), [], true
    job["steps"].each_with_index do |step, i|
      wants = step["if"].to_s
      known["steps.#{step["id"]}.outcome"] = "skipped"
      next unless (good || wants.match?(/always\(\)|cancelled\(\)/)) && (wants.empty? || value(wants, known))
      next unless step["run"]
      out, add, set = "#{@at}/out#{i}", "#{@at}/path#{i}", "#{@at}/env"
      File.write(out, ""); File.write(add, ""); FileUtils.touch(set)
      env = @outer.merge(File.readlines(set, chomp: true).to_h { |one| one.split("=", 2) }, fill(job["env"], known), fill(step["env"], known), "GITHUB_OUTPUT" => out, "GITHUB_ENV" => set, "GITHUB_PATH" => add)
      env["PATH"] = (path.reverse + [env["PATH"]]).join(":")
      File.write("#{@at}/step.sh", step["run"])
      said, done = Open3.capture2e(env, "/bin/bash", "-e", "#{@at}/step.sh", chdir: File.join(@repo, step["working-directory"].to_s), unsetenv_others: true)
      @log << said
      good &&= done.success?
      known["steps.#{step["id"]}.outcome"] = done.success? ? "success" : "failure"
      File.readlines(out, chomp: true).each { |one| key, is = one.split("=", 2); known["steps.#{step["id"]}.outputs.#{key}"] = is }
      path += File.readlines(add, chomp: true)
    end
    @ended[name] = good
    @given = (@given || {}).merge(fill(job["outputs"], known).transform_keys { |key| "needs.#{name}.outputs.#{key}" })
  end

  def names
    @calls.map { |one| one.split.first }
  end

  def good?
    @ended.values.all?
  end

  def secret?
    [SHA1, NAME, "Muster", "ABCDE12345"].any? { |one| @log.downcase.include?(one.downcase) }
  end

end

BETA = %w[toolchain check toolchain certificate signed publish]
def case_of(what, wants, jobs: nil, good: true, kept: false, **how, &more)
  at_once { look_at(what, wants, jobs, good, kept, World.new(**how), &more) }
end

def look_at(what, wants, jobs, good, kept, w)
  ok(what, w.names == wants && w.left.empty? && w.good? == good && (jobs.nil? || w.jobs == jobs) && !w.secret?,
     "called: #{w.calls.join("; ")}", "wanted: #{wants.join("; ")}", "jobs: #{w.jobs}, good: #{w.good?}, left: #{w.left}, names the certificate: #{w.secret?}", w.log)
  # What Blood built goes at both ends of a job, however it ended. A dry run by hand leaves that alone. What a cancelled run left goes in every job.
  stays = (w.jobs.empty? ? [LEFT] : []) + (w.jobs != ["dry-run"] && !w.jobs.empty? && !kept ? [] : ["blood/build"]) + ["build/other/old"]
  ok("  of what was there before stays: #{stays.join(", ")}", w.builds == stays, w.builds)
  yield w if block_given?
end

# A push to main.
case_of("a change of the app gives a beta", BETA) do |w|
  one = w.envs.find { |one| one[0] == "signed" }
  ok("  before the upload the engine's rule is looked at with the certificate and team of project.yml, in the folder of the run",
     w.calls[-2] == "signed #{SHA1} #{TEAM}" && w.notes.include?("certificate find #{NAME} #{TEAM}") && w.signs.start_with?("BLOOD=#{w.temp}/blood."), w.calls, w.signs)
  ok("  the check is the one for a release", w.calls[1] == "check --release", w.calls)
  ok("  it sees no token, and its log says neither the certificate nor the team", one && one[5] == "" && one[6] == "0" && w.log.include?("signed for team (the team), by (the certificate)") && !w.log.include?(TEAM), one, w.log)
  ok("  what an earlier run packed is gone before", !w.log.include?("old build"), w.log)
end
case_of("only the label: no beta, and a release", %w[toolchain check promote], files: ["README.md"], labelled: true)
case_of("a change of the app, in a PR with the label: a beta and a release", BETA + %w[promote], labelled: true)
{ "toolchain" => 1, "check" => 2, "certificate" => 4, "signed" => 5, "publish" => 6 }.each do |one, runs|
  case_of("#{one} fails: nothing after it, no upload and no release", BETA[0, runs], labelled: true, fails: one, good: false)
end

# The room on the disk. What is needed is enough.
case_of("room enough: it is looked at before the check and before the beta", BETA, room: [NEEDS, AFTER]) do |w|
  ok("  each time before anything else is made", room_of(w) == ROOM * 2, w.notes)
end
{ "too little" => [NEEDS - 1], "none" => [0], "a word" => ["-"], "nothing" => [""] }.each do |what, room|
  case_of("df says #{what}: no check, no build, no upload", [], jobs: ["check"], labelled: true, room: room, good: false) do |w|
    says = room[0].is_a?(Integer) ? "Only #{room[0] / 1_048_576} GB are free on this Mac, and a release needs #{NEEDS / 1_048_576} GB. This run ends here" : "can't be read. This run ends here"
    ok("  and it says so", w.log.include?(says), w.log)
  end
end
case_of("what the check built can't be removed: Blood's own folder goes all the same, the job fails, and there is no beta", BETA[0, 2], jobs: ["check"], fails: "tracked", good: false, kept: true) do |w|
  ok("  it says why", w.log.include?("blood/build stays: git tracks something in it"), w.log)
end
case_of("df fails: the same", [], jobs: ["check"], fails: "df", good: false)
case_of("too little only after the check: no build and no upload", BETA[0, 2], labelled: true, room: [NEEDS, AFTER - 1], good: false)
at_once { ok("each of the two asks for more than a run was seen to take", [NEEDS, AFTER].all? { |one| one > 4 * 1_048_576 }, NEEDS, AFTER) }
case_of("nothing to release: too little stops nothing", BETA[0, 2], files: ["README.md"], newest: "Built from `HEAD`", room: [0])

# "Run workflow".
DRY = %w[toolchain certificate trial signed publish]
["refs/heads/main", "refs/heads/some/branch"].each do |ref|
  case_of("Run workflow, #{ref}: a dry run alone", DRY, jobs: ["dry-run"], event: "workflow_dispatch", ref: ref) do |w|
    ok("  it calls no gh, and no step sees a token", w.notes.none? { |one| one.start_with?("gh ") } && w.envs.all? { |one| one[5] == "" && one[6] == "0" }, w.notes, w.envs)
    ok("  it uploads nothing and says so to the script", w.calls.last.start_with?("publish --dry-run --out #{w.temp}/blood.") && w.calls.last.end_with?("--team #{TEAM}"), w.calls.last)
    inside = w.envs.all? { |one| one[1..3].all? { |at| at.start_with?("#{w.temp}/blood.") } && one[4].end_with?("/home") }
    ok("  all of it works in the folder of the run, with the user's own HOME", inside, w.envs)
    ok("  the trial, the engine's rule and the dry run get the certificate, and Blood is the run's own",
       w.calls[2, 2] == ["trial #{SHA1}", "signed #{SHA1} #{TEAM}"] && w.signs.match?(%r{\ABLOOD=#{w.temp}/blood\.\w+/blood/bin/blood PACK_SIGN=#{SHA1}\z}), w.calls, w.signs)
    ok("  the log says kind and team", w.log.include?("Apple Development, team #{TEAM}") && w.log.include?("Authority=(the certificate)"), w.log)
  end
end
DRY[0..1].each_with_index { |one, i| case_of("#{one} fails: nothing after it, and nothing is left", DRY[0..i], jobs: ["dry-run"], event: "workflow_dispatch", fails: one, good: false) }
# With the certificate found, each of the three that need it runs. The job fails all the same, and what runs last is still a dry run.
["trial", "no-answer", "no-words", "signed", "trial signed", "no-answer signed publish", "publish"].each do |fails|
  case_of("#{fails}, of the last three: all of them run, the job fails and nothing is left", DRY, jobs: ["dry-run"], event: "workflow_dispatch", fails: fails, good: false) do |w|
    ok("  and it uploads nothing", w.calls.last.start_with?("publish --dry-run --out #{w.temp}/blood.") && w.notes.none? { |one| one.start_with?("gh ") }, w.notes)
  end
end
case_of("the folder's path has 75 letters: all of it runs", DRY, jobs: ["dry-run"], event: "workflow_dispatch", letters: 75)
case_of("it has 76, too many for a socket: nothing runs", [], jobs: ["dry-run"], event: "workflow_dispatch", letters: 76, good: false)

# A pull request, and ci.yml by hand.
CHECKS = %w[toolchain check]
NEEDS_CI = File.read("#{ROOT}/.github/workflows/ci.yml")[/space\.sh (\d+)/, 1].to_i * 1_048_576
def pull(what, wants, files: ["blood/mac/main.blood"], room: [NEEDS_CI], **how, &more)
  case_of("pull request: #{what}", wants, flow: CI, event: "pull_request", ref: "refs/pull/5/merge", from: "o/r", files: files, room: room, **how, &more)
end
pull("the check looks at what the PR changes", CHECKS, jobs: ["build-and-test"]) do |w|
  ok("  it gets the base", w.calls.last == "check --base HEAD^1", w.calls)
  ok("  no step sees a token, and none calls gh", w.envs.all? { |one| one[5] == "" && one[6] == "0" } && w.notes.none? { |one| one.start_with?("gh ") }, w.envs)
end
[["docs/a.md", "README.md"], ["project.yml"]].each { |files| pull("only #{files.join(" and ")} changed: nothing is checked, and the job main asks for passes", [], jobs: ["build-and-test"], files: files) { |w| ok("  and nobody looks at the disk", w.notes.grep(LOOKS).empty?, w.notes) } }
%w[.github/workflows/ios.yml scripts/ci-ios-plan.sh scripts/ci-release-plan.sh scripts/ci-promote-plan.sh].each { |one| pull("#{one} changed, which the tests read: it runs", CHECKS, files: [one]) }
pull("only what looks like blood/ changed: nothing is checked either", [], files: %w[docs/blood/a.md bloody/a.blood], jobs: ["build-and-test"])
{ "docs/old.blood" => "moved out of blood/", nil => "deleted in blood/" }.each { |to, what| pull("a file is #{what}: it runs", CHECKS, files: [], moved: { "blood/mac/old.blood" => to }) }
pull("what changed can't be told: it runs", CHECKS, files: ["README.md"], shallow: true)
pull("too little room: nothing is fetched or checked, and the job fails", [], room: [NEEDS_CI - 1], good: false) { |w| ok("  and it says for what", w.log.include?("and this check needs #{NEEDS_CI / 1_048_576} GB"), w.log) }
pull("Blood can't be fetched: its check doesn't run, and the job fails", CHECKS[0, 1], fails: "toolchain", good: false)
pull("the check fails: the job does, and nothing is left", CHECKS, fails: "check", good: false)
pull("what it built can't be removed: Blood's own folder goes all the same, and the job fails", CHECKS, fails: "tracked", good: false, kept: true)
pull("one from a fork runs nothing", [], jobs: [], from: "somebody/r")
case_of("ci.yml by hand: all of its steps", CHECKS, flow: CI, event: "workflow_dispatch", room: [NEEDS_CI], jobs: ["build-and-test"]) { |w| ok("  it gets --all", w.calls.last == "check --all", w.calls) }
at_once do
  job = CI["jobs"]["build-and-test"]
  ok("ci.yml has one job, with the name that main requires", CI["jobs"].keys == ["build-and-test"] && !job.key?("name"), CI["jobs"].keys)
  ok("  no label starts it or any other", Dir["#{ROOT}/.github/workflows/*.yml"].none? { |one| File.read(one)[/^on:.*?^\S/m].include?("types") })
  sum = job["steps"].sum { |one| one["timeout-minutes"].to_i }
  ok("  its limit is at least 10 minutes more than its steps' together", job["timeout-minutes"] >= sum + 10, "sum #{sum}, job #{job["timeout-minutes"]}")
  ok("  it has the base of the PR in its checkout", job["steps"][0]["with"]["fetch-depth"] == 2, job["steps"][0])
end

# The iPhone app: archived for a pull request, uploaded for a push to main.
NEEDS_IOS = IOS_TEXT.scan(/space\.sh (\d+)/).map { |one| one[0].to_i * 1_048_576 }.max
ARCHIVE, UPLOAD = %w[toolchain iphone], %w[toolchain upload]
def iphone(what, wants, files: ["blood/ios/main.blood"], room: [NEEDS_IOS], **how, &more)
  case_of("ios.yml, #{what}", wants, flow: IOS, files: files, room: room, **how, &more)
end
[["a pull request: an archive", ARCHIVE, ["build"], { event: "pull_request", ref: "refs/pull/5/merge", from: "o/r" }], ["a push to main: an upload", UPLOAD, ["testflight"], {}]].each do |what, wants, jobs, how|
  iphone(what, wants, jobs: jobs, **how) do |w|
    ok("  room is looked for before Blood is fetched", room_of(w) == ROOM, w.notes)
    ok("  Blood and its packages are the run's own", w.signs.match?(%r{\A#{w.temp}/blood\.\w{6}/blood/home/\.cache/blood/pkgs wait=#{jobs == ["testflight"] ? 1 : ""}\z}), w.signs)
    ok("  no step is given a token", w.envs.all? { |one| one[5] == "" && one[6] == "0" }, w.envs)
    ok("  the archive has no version of an upload", w.calls.last == "iphone archive 0.0.1 1", w.calls) if jobs == ["build"]
  end
  iphone("  too little room: nothing is fetched, and the job fails", [], jobs: jobs, room: [NEEDS_IOS - 1], good: false, **how) { |w| ok("  and it says for what", w.log.include?("and the iPhone app needs #{NEEDS_IOS / 1_048_576} GB"), w.log) }
  iphone("  Blood can't be fetched: nothing is built, and nothing is left", wants[0, 1], jobs: jobs, fails: "toolchain", good: false, **how)
  iphone("  the last step fails: the job does, and nothing is left", wants, jobs: jobs, fails: wants.last, good: false, **how)
  iphone("  what it built can't be removed: Blood's own folder goes all the same, and the job fails", wants, jobs: jobs, fails: "tracked", good: false, kept: true, **how)
end
iphone("one from a fork runs nothing", [], jobs: [], event: "pull_request", ref: "refs/pull/5/merge", from: "somebody/r")
{ "HEAD" => "nothing changed since the last upload", "HEAD^" => "the last upload is less than a day old" }.each do |sent, what|
  iphone("#{what}: no upload", [], jobs: ["testflight"], sent: sent, room: [0]) { |w| ok("  and nobody looks at the disk or clears it", room_of(w).empty?, w.notes) }
end
by_hand = { event: "workflow_dispatch", jobs: %w[build testflight] }
iphone("by hand on main: an archive, and an upload only when it is due", ARCHIVE, sent: "HEAD^", **by_hand)
iphone("by hand on main with `force`: an upload at any time", ARCHIVE + UPLOAD, sent: "HEAD", force: "true", **by_hand)
iphone("by hand on a branch: an archive alone, also with `force`", ARCHIVE, event: "workflow_dispatch", ref: "refs/heads/some/branch", force: "true", jobs: ["build"])
at_once do
  build, sends = IOS["jobs"].values_at("build", "testflight")
  ok("ios.yml has these two jobs, and the upload alone may write", IOS["jobs"].size == 2 && IOS["permissions"] == { "contents" => "read" } && !build.key?("permissions") && sends["permissions"] == { "contents" => "write" }, IOS["jobs"].keys)
  ok("  the archive's checkout keeps no token, and the upload's is all of main with its tags", build["steps"][0]["with"]["persist-credentials"] == false && sends["steps"][0]["with"].values_at("ref", "fetch-depth") == ["main", 0], sends["steps"][0])
  ok("  one upload at a time, and none is cut off", sends["concurrency"]["cancel-in-progress"] == false && IOS["concurrency"]["cancel-in-progress"] == "${{ github.event_name == 'pull_request' }}", sends["concurrency"], IOS["concurrency"])
end

# The one script that removes a build folder and what a cancelled run left, in a repo of its own for each case. Other folders lie beside it.
def clear(what, says, gone: false, good: gone, env: nil, args: ["blood/build"])
  path = "blood/build"
  at_once do
    Dir.mktmpdir("clear", "/private/tmp") do |at|
      repo, all = "#{at}/repo", -> { Dir.glob("#{at}/**/*", File::FNM_DOTMATCH).reject { |one| one.include?("/.git/") } }
      ["blood/build/db", "blood/other", "build/other"].each { |one| %w[repo else].each { |to| FileUtils.mkdir_p("#{at}/#{to}/#{one}"); File.write("#{at}/#{to}/#{one}/old", "") } }
      File.write("#{repo}/blood/.gitignore", "/build/\n")
      git = ->(*more) { system("git", "-C", repo, *more, out: File::NULL) || raise("git #{more}") }
      git["init", "-q"]
      # What lies at `one` moves to a place outside, and a link to that takes its place.
      link = ->(one) { File.rename("#{repo}/#{one}", "#{at}/moved"); File.symlink("#{at}/moved", "#{repo}/#{one}") }
      yield path, repo, git, link if block_given?
      before = all[]
      said, done = Open3.capture2e({ "GITHUB_WORKSPACE" => env || repo }, "#{ROOT}/blood/scripts/pack/clear.sh", *args, chdir: repo)
      lost = before - all[]
      right = gone ? lost.any? && lost.all? { |one| "#{one}/".start_with?("#{repo}/#{path}/") } && !File.exist?("#{repo}/#{path}") : lost.empty?
      ok("clear.sh, #{what}: #{gone ? "it goes, and nothing else" : "nothing goes"}", done.success? == good && said.match?(says) && right, said, lost)
    end
  end
end
clear("an ignored folder", /^\S+ is removed, 0\.0 GB; \d+\.\d GB was free before, \d+\.\d GB after$/, gone: true)
clear("a link in the folder", / is removed, /, gone: true) { |path, repo| File.symlink("#{repo}/build/other", "#{repo}/#{path}/link") }
clear("no folder", / isn't there; \d+\.\d GB is free$/, good: true) { |path, repo| FileUtils.rm_r("#{repo}/#{path}") }
clear("GITHUB_WORKSPACE is empty", / stays: GITHUB_WORKSPACE is empty/, env: "")
clear("the folder is a link", %r{ stays: blood/build is a link}) { |path, _, _, link| link[path] }
clear("the one above it is a link", / stays: blood is a link/) { |path, _, _, link| link[File.dirname(path)] }
clear("it is a file", / stays: it is no folder/) { |path, repo| FileUtils.rm_r("#{repo}/#{path}"); File.write("#{repo}/#{path}", "") }
clear("git doesn't ignore it", / stays: git doesn't ignore it/) { |path, repo| File.write("#{repo}/blood/.gitignore", "") }
clear("git tracks a file in it", / stays: git tracks something in it/) { |path, _, git| git["add", "-f", path] }
[[], [""], ["build/other"], ["blood/build/"], ["blood/"], ["."], ["blood/../build/other"], %w[blood/build build/other], %w[blood -x]].each { |args| clear("asked for #{args}", /::error::clear.sh clears blood or blood\/build, and nothing else/, args: args) }

# `clear.sh blood`, by the script that lies in the checkout, as in a job. What is tracked, ignored or outside blood/ stays, and `goes` goes.
def leftovers(what, says, goes: [], good: true, env: nil, by: "repo")
  at_once do
    Dir.mktmpdir("left", "/private/tmp") do |at|
      repo, script, all = "#{at}/repo", "blood/scripts/pack/clear.sh", -> { Dir.glob("#{at}/**/*", File::FNM_DOTMATCH).reject { |one| one.include?("/.git/") || File.directory?(one) && !File.symlink?(one) }.to_h { |one| [one.delete_prefix("#{at}/"), File.file?(one) ? File.read(one) : ""] } }
      put = ->(one, text = "x") { FileUtils.mkdir_p(File.dirname("#{at}/#{one}")); File.write("#{at}/#{one}", text) }
      %w[repo else].each { |to| FileUtils.mkdir_p("#{at}/#{to}/blood/scripts/pack"); FileUtils.cp("#{ROOT}/#{script}", "#{at}/#{to}/#{script}") }
      put["repo/blood/.gitignore", "/build/\n*.pyc\n"]; put["repo/blood/rules/rules.blood"]; put["repo/scripts/a.sh"]
      git = ->(*more) { system("git", "-C", repo, "-c", "user.name=Mara", "-c", "user.email=mara@example.invalid", "-c", "commit.gpgsign=false", *more, out: File::NULL, err: File::NULL) || raise("git #{more}") }
      git["init", "-q"]; git["add", "-A"]; git["commit", "-qm", "It"]
      # Ignored, outside blood/ and outside the checkout. A tracked file with a change is the checkout's to mend.
      %w[repo/blood/build/db/one repo/blood/scripts/a.pyc repo/new.txt repo/scripts/new.sh repo/build/other else/blood/rules/new.blood].each { |one| put[one] }
      put["repo/blood/rules/rules.blood", "changed"]
      link = ->(one) { File.rename("#{repo}/#{one}", "#{at}/moved"); File.symlink("#{at}/moved", "#{repo}/#{one}") }
      yield put, repo, git, link if block_given?
      before = all[]
      said, done = Open3.capture2e({ "GITHUB_WORKSPACE" => env ? env.sub("AT", at) : repo }, "#{at}/#{by}/#{script}", "blood", chdir: repo)
      FileUtils.chmod_R("u+w", at)
      after = all[]
      right = (before.keys - after.keys).sort == goes.map { |one| "repo/#{one}" }.sort && after.all? { |one, text| before[one] == text }
      ok("clear.sh blood, #{what}: #{goes.empty? ? "nothing goes" : "that goes, and nothing else"}", done.success? == good && said.match?(says) && right, said, before.keys - after.keys)
    end
  end
end
ENDS = /\A::error::What an earlier run left in blood\/ can't be cleared, so this run ends here: /
leftovers("nothing is left there", /\ANothing was left in blood\/$/)
leftovers("a file of another branch, one in a folder of its own and one whose name has a space", %r{\ARemoving blood/new/\nRemoving blood/rules/another\.blood\nRemoving "?blood/rules/two words\.blood"?\n\z}, goes: ["blood/rules/another.blood", "blood/new/deep/it.blood", "blood/rules/two words.blood"]) do |put, *|
  ["rules/another.blood", "new/deep/it.blood", "rules/two words.blood"].each { |one| put["repo/blood/#{one}"] }
end
leftovers("a repo in it", %r{^Removing blood/inner/$}, goes: ["blood/inner/it"]) { |put, repo| put["repo/blood/inner/it"]; system("git", "init", "-q", "#{repo}/blood/inner") }
leftovers("a link to what is outside", %r{^Removing blood/link$}, goes: ["blood/link"]) { |_, repo| File.symlink("#{File.dirname(repo)}/else", "#{repo}/blood/link") }
leftovers("what can't be removed", ENDS, good: false) { |put, repo| put["repo/blood/shut/it"]; File.chmod(0o555, "#{repo}/blood/shut") }
leftovers("blood is a link", /#{ENDS}blood is a link$/, good: false) { |_, _, _, link| link["blood"] }
leftovers("GITHUB_WORKSPACE is empty", /#{ENDS}GITHUB_WORKSPACE is empty$/, env: "", good: false)
leftovers("it isn't there", /#{ENDS}GITHUB_WORKSPACE is no checkout$/, env: "AT/nowhere", good: false)
leftovers("it is no checkout", /#{ENDS}GITHUB_WORKSPACE is no checkout$/, env: "AT/else", by: "else", good: false)
leftovers("it is a folder in one", /#{ENDS}GITHUB_WORKSPACE is no checkout$/, env: "AT/repo/blood", good: false)
leftovers("it is another checkout than the script's", /#{ENDS}GITHUB_WORKSPACE is another checkout than this script's$/, by: "else", good: false)
leftovers("git doesn't have the script", /#{ENDS}GITHUB_WORKSPACE is another checkout than this script's$/, good: false) { |_, _, git| git["rm", "-q", "--cached", "blood/scripts/pack/clear.sh"] }
at_once do
  jobs = [FLOW, CI, IOS].flat_map { |flow| flow["jobs"].to_a }
  ok("every job checks out by itself and leaves there what git doesn't know", jobs.size == 6 && jobs.all? { |_, job| job["steps"].map { |one| one.dig("with", "clean") if one["uses"].to_s.start_with?("actions/checkout") } == [false] + [nil] * (job["steps"].size - 1) }, jobs.map(&:first))
  jobs.each do |name, job|
    first, left, built = job["steps"]
    ok("#{name}: right after the checkout what an earlier run left in blood/ goes, or the job ends", first["uses"].to_s.start_with?("actions/checkout") && left["run"] == "blood/scripts/pack/clear.sh blood" && (left.keys - %w[name run timeout-minutes]).empty?, first, left)
    ok("  then what it built, before anything else", name == "dry-run" || built["run"] == "blood/scripts/pack/clear.sh blood/build || true" && !built.key?("if"), built)
  end
  ok("no workflow removes a build folder but with clear.sh, or what was packed in it", Dir["#{ROOT}/.github/workflows/*.yml"].flat_map { |one| File.readlines(one).grep(/rm -[a-z]+ .*build/) }.map(&:strip) == ['rm -rf "${GITHUB_WORKSPACE:?}/blood/build/pack"'])
end

# What GitHub reads and no step does.
at_once do
  on = FLOW[true] || FLOW["on"]
  ok("it starts by a push to main or by hand, and by nothing else", on == { "push" => { "branches" => ["main"] }, "workflow_dispatch" => nil }, on)
  dry = FLOW["jobs"]["dry-run"]
  ok("the dry run may only read", FLOW["permissions"] == { "contents" => "read" } && dry["permissions"] == { "contents" => "read" } && !dry.key?("env"), dry["permissions"])
  calls = dry["steps"].map { |one| one["run"] }.compact.join("\n").lines.grep(/publish|promote|\bgh /)
  ok("it can only publish as a dry run", calls.size == 1 && calls.all? { |one| one.match?(/publish\.sh --dry-run /) }, calls)
  uses = dry["steps"].map { |one| one["uses"] }.compact
  ok("it leaves no token in its checkout", uses == ["actions/checkout@v4"] && dry["steps"][0]["with"]["persist-credentials"] == false, dry["steps"][0])
  FLOW["jobs"].merge(IOS["jobs"]).each do |name, job|
    steps = job["steps"].select { |one| one["run"] }
    sum = steps.sum { |one| one["timeout-minutes"].to_i }
    ok("#{name}: each step has a limit, and the job's is at least 10 minutes more than their sum", steps.size > 2 && steps.all? { |one| one["timeout-minutes"] } && job["timeout-minutes"] >= sum + 10,
       "sum #{sum}, job #{job["timeout-minutes"]}", steps.reject { |one| one["timeout-minutes"] })
  end
  runs = Dir[*%w[blood/pack/* scripts/ci-*-plan.sh blood/scripts/pack/**/* .github/workflows/rune-release.yml].map { |one| "#{ROOT}/#{one}" }] - [File.expand_path(__FILE__)]
  python = runs.select { |one| File.file?(one) && File.binread(one).match?(/python|\.py\b/in) }
  ok("nothing that it runs needs Python, but for blood/scripts/check.sh", runs.size > 10 && python.empty?, python)
  ok("only the release job may write", FLOW["jobs"].select { |_, job| job["permissions"].to_h.value?("write") }.keys == ["release"])
end
[["push", "refs/heads/other"], ["pull_request", "refs/heads/main"], ["schedule", "refs/heads/main"]].each { |event, ref| case_of("#{event} on #{ref} would run no job", [], jobs: [], event: event, ref: ref) }

# What holds for every workflow there is. The repo is public, and all of them run on a Mac of our own.
ALL = Dir["#{ROOT}/.github/workflows/*"].to_h { |one| [File.basename(one), File.read(one).then { |text| [text, YAML.load(text)] }] }
at_once { ok("there are the workflows we know, and no other", ALL.keys.sort == %w[ci.yml ios.yml rune-release.yml], ALL.keys) }
ALL.each do |file, (text, flow)|
  on = flow[true] || flow["on"]
  jobs = flow["jobs"].values
  at_once do
    # Others, as pull_request_target or workflow_run, would give what comes from a fork a token of ours.
    ok("#{file} starts by a push to main, by a pull request or by hand, and by nothing else", (on.keys - %w[push pull_request workflow_dispatch]).empty? && [nil, ["main"]].include?(on.dig("push", "branches")) && (on["push"].nil? || on["push"].keys == ["branches"]), on)
    ok("  each job runs on the build Mac, and none is a workflow from elsewhere", jobs.all? { |job| job["runs-on"] == %w[self-hosted clawban-build-mac] && !job.key?("uses") }, jobs.map { |job| job["runs-on"] })
    ok("  no switch outside the repo", !text.match?(/\bvars\b\s*[.\[]/), text.lines.grep(/vars/))
    publish = flow["jobs"].select { |_, job| job["steps"].any? { |step| step["run"].to_s.gsub(/^\s*#.*/, "").match?(/(?<![\w-])(publish|promote)\.sh(?! --dry-run )/) } }.keys
    ok("  #{file == "rune-release.yml" ? "its release job alone publishes" : "it publishes nothing"}", publish == (file == "rune-release.yml" ? ["release"] : []), publish)
  end
  next unless on.key?("pull_request")
  at_once do
    from = ->(repo) { { "github.event_name" => "pull_request", "github.ref" => "refs/pull/5/merge", "github.repository" => "o/r", "github.event.pull_request.head.repo.full_name" => repo } }
    runs = ->(repo) { flow["jobs"].select { |_, job| !job["if"] || value(job["if"], from[repo]) }.keys }
    ok("  a pull request from a fork runs none of its jobs, one from here does", runs["somebody/r"].empty? && !runs["o/r"].empty?, runs["somebody/r"], runs["o/r"])
  end
end
# Only the first program of a step is told that its job is cancelled. check.sh ends what it finds of its own then, and the runner's clean-up what is left.
EXEC = { "ci.yml" => 2, "rune-release.yml" => 1 }.freeze
EXEC.each { |file, many| at_once { ok("#{file}: check.sh is the first program of its step", ALL[file][0].scan(%r{(\S+) blood/scripts/check\.sh --}) == [["exec"]] * many) } }
at_once { ok("ci.yml can't write", CI["permissions"] == { "contents" => "read" } && CI["jobs"].values.none? { |job| job.key?("permissions") }, CI["permissions"]) }

# Copies of the older app that come late still get the build that their last signed file names, by its address.
at_once do
  ours = Dir[*%w[.github/workflows/* scripts/**/* blood/pack/* blood/scripts/**/*].map { |one| "#{ROOT}/#{one}" }].select { |one| File.file?(one) } - [File.expand_path(__FILE__)]
  gone = ours.select { |one| File.binread(one).match?(/release\s+delete|delete-asset|cleanup-tag|(-X|--method)[ =]?['"]?DELETE|push\s[^\n]*(--delete|\s-d\s|\s:refs)/n) }
  ok("no script of ours deletes a release, a file of one or a tag", ours.size > 50 && gone.empty?, ours.size, gone)
end

said = $all.map { "" }
todo = (0...$all.size).to_a
4.times.map { Thread.new { while (i = todo.shift) do Thread.current[:said] = said[i] = +""; $all[i].call end } }.each(&:join)
puts said
exit $failed
