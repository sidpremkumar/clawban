#!/usr/bin/ruby
# Does what .github/workflows/rune-release.yml and ci.yml say, here, in a made-up repo: which jobs and steps run, in which order, and what is left
# when one fails. At the end, what holds for every workflow there is. The texts of the workflows and of the plan scripts are the real ones. All that they call is a stand-in that only notes that it was called,
# gh among them, so nothing is built, signed or uploaded. Usage: workflow_tests.rb
require "yaml"; require "json"; require "tmpdir"; require "fileutils"; require "open3"
ROOT = File.expand_path("../../..", __dir__)
TEXT = File.read("#{ROOT}/.github/workflows/rune-release.yml")
FLOW = YAML.load(TEXT)
CI = YAML.load_file("#{ROOT}/.github/workflows/ci.yml")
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

# How space.sh asks for what is free. clear.sh asks too, of the checkout.
# What clear.sh takes away for now, besides blood/build.
ONCE = %w[rust/target/ci-feat-blood-port rust/target/ci-clawban-blood-ci-checks]
LOOKS = %r{^df -Pk blood/}

# An `if` of a workflow, or a text with ${{ }}. What it doesn't know stops the test.
def value(text, known)
  code = text[/\A\s*\$\{\{(.*)\}\}\s*\z/m, 1] || text
  code = code.gsub(/'[^']*'|\b(?:github|needs|steps|runner)(?:\.[\w-]+)+/) { |one| (one.start_with?("'") ? one[1..-2] : known.fetch(one) { one.start_with?("steps.", "needs.", "github.event.") ? "" : raise(one) }).dump }
  code = code.gsub("always()", "true").gsub("cancelled()", "false")
  raise "what is #{code}" unless code.gsub(/"(?:[^"\\]|\\.)*"/, "").match?(/\A(?:[\s()!=&|]|true|false)*\z/)
  eval(code) # rubocop:disable Security/Eval
end

class World
  attr_reader :calls, :envs, :log, :jobs, :left, :notes, :signs, :temp, :builds
  def initialize(switch: nil, files: ["rust/crates/a.rs"], message: "Change", newest: "Built from `BASE`", labelled: false, event: "push", ref: "refs/heads/main", fails: "", letters: nil, room: [NEEDS], flow: FLOW, from: "")
    # In /tmp, for the workflow takes no long path. The folder of a dry run has 13 letters more than this one of all runs.
    Dir.mktmpdir("flow", "/private/tmp") { |at| @temp = letters ? "#{at}/#{"x" * (letters - 14 - at.size)}" : "#{at}/temp"; run(File.realpath(at), switch, files, message, newest, labelled, event, ref, fails, room, flow, from) }
  end

  def git(*args)
    Open3.capture2e("git", "-C", @repo, "-c", "user.name=Mara", "-c", "user.email=mara@example.invalid", "-c", "commit.gpgsign=false", *args).then { |out, done| done.success? ? out.strip : raise(out) }
  end


  def run(at, switch, files, message, newest, labelled, event, ref, fails, room, flow, from)
    @at, @repo = at, "#{at}/repo"
    FileUtils.mkdir_p(%W[#{@repo}/scripts #{@repo}/blood/pack #{at}/bin #{at}/home/.cargo/bin #{@temp}])
    %w[ci-release-plan.sh ci-promote-plan.sh].each { |one| FileUtils.cp("#{ROOT}/scripts/#{one}", "#{@repo}/scripts/") }
    stand_in("#{@repo}/rust/scripts/check.sh", "rust-check")
    stand_in("#{@repo}/scripts/rune/publish-update.sh", "rust-publish")
    stand_in("#{@repo}/scripts/rune/promote-release.sh", "rust-promote")
    stand_in("#{@repo}/blood/pack/certificate.sh", "certificate", "echo #{SHA1}")
    # Some folders of the real one can't be written, so they don't go by themselves.
    stand_in("#{@repo}/blood/pack/toolchain.sh", "toolchain", 'mkdir -p "$1/bin" "$1/shut" && touch "$1/shut/it" && printf "#!/bin/bash\n" >"$1/bin/blood" && chmod 755 "$1/bin/blood" && chmod 555 "$1/shut"')
    stand_in("#{@repo}/blood/scripts/check.sh", "blood-check", "command -v blood >/dev/null || exit 9; #{BUILDS}")
    stand_in("#{@repo}/blood/pack/publish.sh", "blood-publish", 'echo "BLOOD=$BLOOD PACK_SIGN=${PACK_SIGN:-}" >>"$CALLS.sign"; [ ! -e blood/build/pack ] || echo "blood-publish found an old build"; ' + BUILDS)
    stand_in("#{@repo}/blood/pack/promote.sh", "blood-promote")
    stand_in("#{@repo}/blood/proofs/signtrial/trial.sh", "trial", "echo 'Authority=#{NAME}'; case \" $FAIL \" in *' no-answer '*) echo 'NO ANSWER'; exit 10 ;; *' no-words '*) ;; *) echo 'ANSWER: it loads without the entitlement' ;; esac")
    stand_in("#{@repo}/blood/scripts/pack/signed.sh", "signed", 'echo "note  an engine signed for team $2, by $1"')
    stand_in("#{at}/bin/rustup", "rustup")
    FileUtils.mkdir_p("#{@repo}/blood/scripts/pack"); %w[space.sh clear.sh].each { |one| FileUtils.cp("#{ROOT}/blood/scripts/pack/#{one}", "#{@repo}/blood/scripts/pack/") }
    { "blood" => "/build/", "rust" => "target/" }.each { |one, what| File.write("#{@repo}/#{one}/.gitignore", "#{what}\n") }
    FileUtils.cp("#{ROOT}/blood/scripts/facts.py", "#{@repo}/blood/scripts/"); File.write("#{@repo}/blood/workspace.blood", "Workspace { toolchain: \"1\" }\n")
    # What is free, first and once Blood was checked.
    stand_in("#{at}/bin/df", "df", "free='#{room[0]}'; ! grep -q ^blood-check \"$CALLS\" || free='#{room[-1]}'; printf 'Filesystem 1024-blocks Used Available Capacity Mounted on\\n/dev/disk1 9 9 %s 9%% /\\n' \"$free\"")
    stand_in("#{at}/bin/cargo", "cargo")
    stand_in("#{at}/bin/gh", "gh", <<~'SH')
      jq="" from=""
      for ((i = 1; i <= $#; i++)); do [ "${!i}" != --jq ] || { i=$((i + 1)); jq="${!i}"; }; done
      case "$*" in *releases/latest*) from=latest ;; "pr list"*) from=pulls ;; "release view"*) from=view ;; *releases*) from=releases ;; *) exit 8 ;; esac
      jq -r "$jq" "$CALLS.$from"
    SH
    File.write("#{@repo}/project.yml", "settings:\n  CODE_SIGN_IDENTITY: \"#{NAME}\"\n  DEVELOPMENT_TEAM: #{TEAM}\n")
    git("init", "-q", "-b", "main"); git("add", "-A"); git("commit", "-qm", "Base")
    base = git("rev-parse", "HEAD")
    File.write("#{@repo}/blood/pack/switch", switch) if switch
    files.each { |one| FileUtils.mkdir_p("#{@repo}/#{File.dirname(one)}"); File.write("#{@repo}/#{one}", "changed\n") }
    git("add", "-A"); git("commit", "-q", "--allow-empty", "-m", message)
    @head = git("rev-parse", "HEAD")
    # Left there by the run before, and what isn't Blood's.
    ["blood/build/pack/programs", "blood/build/sparkle", "rust/target/ci-main", *ONCE].each { |one| FileUtils.mkdir_p("#{@repo}/#{one}"); File.write("#{@repo}/#{one}/old", "") }
    calls = "#{at}/calls"
    FileUtils.touch([calls, "#{calls}.env", "#{calls}.sign"])
    release = ->(body) { { tag_name: "v0.1.2", draft: false, html_url: "u", body: body.gsub("BASE", base).gsub("HEAD", @head) } }
    File.write("#{calls}.latest", JSON.dump(release["Promoted at `#{base}`"]))
    File.write("#{calls}.releases", JSON.dump([release[newest]]))
    File.write("#{calls}.view", JSON.dump(tagName: "v0.1.2", url: "u"))
    File.write("#{calls}.pulls", JSON.dump(labelled ? [{ number: 5, title: "It", mergeCommit: { oid: @head } }] : []))
    @github = { "github.event_name" => event, "github.ref" => ref, "github.token" => "a-token", "github.repository" => "o/r", "github.workspace" => @repo, "runner.temp" => @temp,
                "github.base_ref" => "some/base", "github.ref_name" => "main", "github.event.pull_request.head.repo.full_name" => from }
    @outer = { "PATH" => "#{at}/bin:/usr/bin:/bin:/usr/sbin:/sbin:#{File.dirname(`which jq`.strip)}", "HOME" => "#{at}/home", "CALLS" => calls, "FAIL" => fails, "RUNNER_TEMP" => @temp,
               "GITHUB_WORKSPACE" => @repo, "GITHUB_REPOSITORY" => "o/r", "GITHUB_SHA" => @head, "GITHUB_EVENT_NAME" => event, "GITHUB_STEP_SUMMARY" => "#{at}/summary" }
    @log, @jobs, @ended = +"", [], {}
    flow["jobs"].each { |name, job| run_job(name, job) }
    @calls = File.readlines(calls, chomp: true).reject { |one| one.start_with?("gh ", "rustup ", "df ") }.map(&:strip)
    @notes = File.readlines(calls, chomp: true)
    @envs = File.readlines("#{calls}.env", chomp: true).map { |one| one.split("|", -1) }
    @signs = File.read("#{calls}.sign").strip
    @left = Dir.children(@temp)
    @builds = ["blood/build", "rust/target/ci-main/old", *ONCE].select { |one| File.exist?("#{@repo}/#{one}") }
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

RUST = %w[rust-check rust-publish]
BLOOD = %w[toolchain blood-check toolchain certificate signed blood-publish]
def case_of(what, wants, jobs: nil, good: true, kept: false, **how, &more)
  at_once { look_at(what, wants, jobs, good, kept, how[:switch] == "on\n", World.new(**how), &more) }
end

def look_at(what, wants, jobs, good, kept, blood, w)
  ok(what, w.names == wants && w.left.empty? && w.good? == good && (jobs.nil? || w.jobs == jobs) && !w.secret?,
     "called: #{w.calls.join("; ")}", "wanted: #{wants.join("; ")}", "jobs: #{w.jobs}, good: #{w.good?}, left: #{w.left}, names the certificate: #{w.secret?}", w.log)
  # What Blood built goes at both ends of a job, however it ended, and at its start the Rust build of the merged branch. A dry run by hand clears nothing.
  ran = w.jobs != ["dry-run"] && !w.jobs.empty?
  stays = (ran && !kept ? [] : ["blood/build"]) + ["rust/target/ci-main/old"] + (ran ? [] : ONCE)
  ok("  of what was built there stays: #{stays.join(", ")}", w.builds == stays, w.builds)
  ok("  nothing of Blood's asks for Rust", w.notes.grep(/^(rustup|cargo) /).empty?, w.notes) if blood && !w.jobs.empty?
  yield w if block_given?
end

# A push to main.
[nil, "off\n", "", "On\n", "on off\n", "\"on\"\n"].each { |is| case_of("switch #{is.inspect}: a change in rust/ gives today's beta", RUST, switch: is) }
case_of("off: a change in blood/ builds nothing", %w[rust-check], switch: "off\n", files: ["blood/mac/main.blood"])
case_of("on: a change in blood/ gives Blood's", BLOOD, switch: "on\n", files: ["blood/mac/main.blood"]) do |w|
  one = w.envs.find { |one| one[0] == "signed" }
  ok("  before the upload the engine's rule is looked at with the certificate and team of project.yml, in the folder of the run",
     w.calls[-2] == "signed #{SHA1} #{TEAM}" && w.notes.include?("certificate find #{NAME} #{TEAM}") && w.signs.start_with?("BLOOD=#{w.temp}/blood."), w.calls, w.signs)
  ok("  the check is the one for a release", w.calls[1] == "blood-check --release", w.calls)
  ok("  it sees no token, and its log says neither the certificate nor the team", one && one[5] == "" && one[6] == "0" && w.log.include?("signed for team (the team), by (the certificate)") && !w.log.include?(TEAM), one, w.log)
  ok("  what an earlier run packed is gone before", !w.log.include?("old build"), w.log)
end
case_of("the merge that turns it on does, too", BLOOD, switch: "on\n", files: [])
case_of("off, and a PR with the label: today's beta and release", RUST + %w[rust-promote], switch: "off\n", labelled: true)
case_of("off, only the label: no beta, today's release", %w[rust-check rust-promote], switch: "off\n", files: ["README.md"], labelled: true)
case_of("on, and a PR with the label: Blood's beta and release", BLOOD + %w[blood-promote], switch: "on\n", files: ["blood/mac/main.blood"], labelled: true)
case_of("off, and the newest is Blood's: nothing is released", %w[rust-check], switch: "off\n", files: ["README.md"], labelled: true, newest: "It\r\nApp: blood\r\nBuilt from `BASE`\r\n", good: false)
case_of("  words that only look like it don't stop it", %w[rust-check rust-promote], switch: "off\n", files: ["README.md"], labelled: true, newest: "Not App: blood\nBuilt from `BASE`")
{ "toolchain" => 1, "blood-check" => 2, "certificate" => 4, "signed" => 5, "blood-publish" => 6 }.each do |one, runs|
  case_of("on, #{one} fails: nothing after it, no upload and no release", BLOOD[0, runs], switch: "on\n", files: ["blood/mac/main.blood"], labelled: true, fails: one, good: false)
end

# The room on the disk. What is needed is enough.
case_of("on, and room enough: it is looked at before the check and before the beta", BLOOD, switch: "on\n", files: ["blood/mac/main.blood"], room: [NEEDS, AFTER]) do |w|
  seen = w.notes.map { |one| one.split.first } & %w[df toolchain]
  ok("  and before anything else is made", seen == %w[df toolchain] && w.notes.grep(LOOKS).size == 2, w.notes)
end
{ "too little" => [NEEDS - 1], "none" => [0], "a word" => ["-"], "nothing" => [""] }.each do |what, room|
  case_of("on, df says #{what}: no check, no build, no upload", [], jobs: ["check"], switch: "on\n", files: ["blood/mac/main.blood"], labelled: true, room: room, good: false) do |w|
    says = room[0].is_a?(Integer) ? "Only #{room[0] / 1_048_576} GB are free on this Mac, and a release needs #{NEEDS / 1_048_576} GB. This run ends here" : "can't be read. This run ends here"
    ok("  and it says so", w.log.include?(says), w.log)
  end
end
case_of("on, what the check built can't be removed: Blood's own folder goes all the same, the job fails, and there is no beta", BLOOD[0, 2], jobs: ["check"], switch: "on\n", files: ["blood/mac/main.blood"], fails: "tracked", good: false, kept: true) do |w|
  ok("  it says why", w.log.include?("blood/build stays: git tracks something in it"), w.log)
end
case_of("on, df fails: the same", [], jobs: ["check"], switch: "on\n", files: ["blood/mac/main.blood"], fails: "df", good: false)
case_of("on, too little only after the check: no build and no upload", BLOOD[0, 2], switch: "on\n", files: ["blood/mac/main.blood"], labelled: true, room: [NEEDS, AFTER - 1], good: false)
at_once { ok("each of the two asks for more than a run was seen to take", [NEEDS, AFTER].all? { |one| one > 4 * 1_048_576 }, NEEDS, AFTER) }
case_of("on, nothing to release: too little stops nothing", BLOOD[0, 2], switch: "on\n", files: ["README.md"], newest: "Built from `HEAD`", room: [0])
case_of("off: too little stops nothing, and nobody looks", RUST + %w[rust-promote], switch: "off\n", labelled: true, room: [0]) { |w| ok("  nobody", w.notes.grep(LOOKS).empty?, w.notes) }

# "Run workflow".
DRY = %w[toolchain certificate trial signed blood-publish]
case_of("Run workflow, off: today's dry run alone", %w[rust-publish], jobs: ["dry-run"], switch: "off\n", event: "workflow_dispatch")
["refs/heads/main", "refs/heads/some/branch"].each do |ref|
  case_of("Run workflow, on, #{ref}: Blood's dry run alone", DRY, jobs: ["dry-run"], switch: "on\n", event: "workflow_dispatch", ref: ref) do |w|
    ok("  it calls no gh, and no step sees a token", w.notes.none? { |one| one.start_with?("gh ") } && w.envs.all? { |one| one[5] == "" && one[6] == "0" }, w.notes, w.envs)
    ok("  it uploads nothing and says so to the script", w.calls.last.start_with?("blood-publish --dry-run --out #{w.temp}/blood.") && w.calls.last.end_with?("--team #{TEAM}"), w.calls.last)
    inside = w.envs.all? { |one| one[1..3].all? { |at| at.start_with?("#{w.temp}/blood.") } && one[4].end_with?("/home") }
    ok("  all of it works in the folder of the run, with the user's own HOME", inside, w.envs)
    ok("  the trial, the engine's rule and the dry run get the certificate, and Blood is the run's own",
       w.calls[2, 2] == ["trial #{SHA1}", "signed #{SHA1} #{TEAM}"] && w.signs.match?(%r{\ABLOOD=#{w.temp}/blood\.\w+/blood/bin/blood PACK_SIGN=#{SHA1}\z}), w.calls, w.signs)
    ok("  the log says kind and team", w.log.include?("Apple Development, team #{TEAM}") && w.log.include?("Authority=(the certificate)"), w.log)
  end
end
DRY[0..1].each_with_index { |one, i| case_of("#{one} fails: nothing after it, and nothing is left", DRY[0..i], jobs: ["dry-run"], switch: "on\n", event: "workflow_dispatch", fails: one, good: false) }
# With the certificate found, each of the three that need it runs. The job fails all the same, and what runs last is still a dry run.
["trial", "no-answer", "no-words", "signed", "trial signed", "no-answer signed blood-publish", "blood-publish"].each do |fails|
  case_of("#{fails}, of the last three: all of them run, the job fails and nothing is left", DRY, jobs: ["dry-run"], switch: "on\n", event: "workflow_dispatch", fails: fails, good: false) do |w|
    ok("  and it uploads nothing", w.calls.last.start_with?("blood-publish --dry-run --out #{w.temp}/blood.") && w.notes.none? { |one| one.start_with?("gh ") }, w.notes)
  end
end
case_of("the folder's path has 75 letters: all of it runs", DRY, jobs: ["dry-run"], switch: "on\n", event: "workflow_dispatch", letters: 75)
case_of("it has 76, too many for a socket: nothing runs", [], jobs: ["dry-run"], switch: "on\n", event: "workflow_dispatch", letters: 76, good: false)

# A pull request, and ci.yml by hand.
CHECKS = %w[rust-check toolchain blood-check]
NEEDS_CI = File.read("#{ROOT}/.github/workflows/ci.yml")[/space\.sh (\d+)/, 1].to_i * 1_048_576
def pull(what, wants, files: ["blood/mac/main.blood"], room: [NEEDS_CI], **how, &more)
  case_of("pull request: #{what}", wants, flow: CI, event: "pull_request", ref: "refs/pull/5/merge", from: "o/r", files: files, room: room, **how, &more)
end
pull("both checks, and Blood's looks at what the PR changes", CHECKS, jobs: ["build-and-test"]) do |w|
  ok("  it gets the base", w.calls.last == "blood-check --base HEAD^1", w.calls)
  ok("  no step sees a token, and none calls gh", w.envs.all? { |one| one[5] == "" && one[6] == "0" } && w.notes.none? { |one| one.start_with?("gh ") }, w.envs)
end
[["rust/crates/a.rs", "README.md"], ["project.yml"], ["fixtures/t3/a.sql"]].each { |files| pull("only #{files.join(" and ")} changed: nothing of Blood's", %w[rust-check], files: files) { |w| ok("  and nobody looks at the disk", w.notes.grep(LOOKS).empty?, w.notes) } }
[".github/workflows/ios.yml", "scripts/ci-ios-plan.sh"].each { |one| pull("#{one} changed, which Blood's tests read: both", CHECKS, files: [one]) }
pull("too little room: nothing is fetched or checked, and the job fails", %w[rust-check], room: [NEEDS_CI - 1], good: false) { |w| ok("  and it says for what", w.log.include?("and this check needs #{NEEDS_CI / 1_048_576} GB"), w.log) }
pull("the Rust check fails: Blood's runs all the same, and the job fails", CHECKS, fails: "rust-check", good: false)
pull("Blood can't be fetched: its check doesn't run, and the job fails", CHECKS[0, 2], fails: "toolchain", good: false)
pull("Blood's check fails: the job does, and nothing is left", CHECKS, fails: "blood-check", good: false)
pull("what it built can't be removed: Blood's own folder goes all the same, and the job fails", CHECKS, fails: "tracked", good: false, kept: true)
pull("one from a fork runs nothing", [], jobs: [], from: "somebody/r")
case_of("ci.yml by hand: both, and all of Blood's steps", CHECKS, flow: CI, event: "workflow_dispatch", room: [NEEDS_CI], jobs: ["build-and-test"]) { |w| ok("  it gets --all", w.calls.last == "blood-check --all", w.calls) }
at_once do
  job = CI["jobs"]["build-and-test"]
  ok("ci.yml has one job, with the name that main requires", CI["jobs"].keys == ["build-and-test"] && !job.key?("name"), CI["jobs"].keys)
  sum = job["steps"].sum { |one| one["timeout-minutes"].to_i }
  ok("  its limit is at least 10 minutes more than its steps' together", job["timeout-minutes"] >= sum + 10, "sum #{sum}, job #{job["timeout-minutes"]}")
  ok("  it has the base of the PR in its checkout", job["steps"][0]["with"]["fetch-depth"] == 2, job["steps"][0])
end

# The one script that removes a build folder, in a repo of its own for each case and for each of its folders. Other folders lie beside them.
def clear(what, says, gone: false, good: gone, env: nil, args: nil)
  ["blood/build", *ONCE].each do |path|
    at_once do
      Dir.mktmpdir("clear", "/private/tmp") do |at|
        repo, all = "#{at}/repo", -> { Dir.glob("#{at}/**/*", File::FNM_DOTMATCH).reject { |one| one.include?("/.git/") } }
        ["blood/build/db", "rust/target/ci-main", "rust/target/debug", *ONCE].each { |one| %w[repo else].each { |to| FileUtils.mkdir_p("#{at}/#{to}/#{one}"); File.write("#{at}/#{to}/#{one}/old", "") } }
        File.write("#{repo}/blood/.gitignore", "/build/\n"); File.write("#{repo}/rust/.gitignore", "target/\n")
        git = ->(*more) { system("git", "-C", repo, *more, out: File::NULL) || raise("git #{more}") }
        git["init", "-q"]
        # What lies at `one` moves to a place outside, and a link to that takes its place.
        link = ->(one) { File.rename("#{repo}/#{one}", "#{at}/moved"); File.symlink("#{at}/moved", "#{repo}/#{one}") }
        yield path, repo, git, link if block_given?
        before = all[]
        said, done = Open3.capture2e({ "GITHUB_WORKSPACE" => env || repo }, "#{ROOT}/blood/scripts/pack/clear.sh", *(args || [path]), chdir: repo)
        lost = before - all[]
        right = gone ? lost.any? && lost.all? { |one| "#{one}/".start_with?("#{repo}/#{path}/") } && !File.exist?("#{repo}/#{path}") : lost.empty?
        ok("clear.sh for #{path}, #{what}: #{gone ? "it goes, and nothing else" : "nothing goes"}", done.success? == good && said.match?(says) && right, said, lost)
      end
    end
  end
end
clear("an ignored folder", /^\S+ is removed, 0\.0 GB; \d+\.\d GB was free before, \d+\.\d GB after$/, gone: true)
clear("a link in the folder", / is removed, /, gone: true) { |path, repo| File.symlink("#{repo}/rust/target/ci-main", "#{repo}/#{path}/link") }
clear("no folder", / isn't there; \d+\.\d GB is free$/, good: true) { |path, repo| FileUtils.rm_r("#{repo}/#{path}") }
clear("GITHUB_WORKSPACE is empty", / stays: GITHUB_WORKSPACE is empty/, env: "")
clear("the folder is a link", %r{ stays: (blood/build|rust/target/ci-\S+) is a link}) { |path, _, _, link| link[path] }
clear("the one above it is a link", %r{ stays: (blood|rust/target) is a link}) { |path, _, _, link| link[File.dirname(path)] }
clear("the first on the way is a link", / stays: (blood|rust) is a link/) { |path, _, _, link| link[path[/\A[^\/]+/]] }
clear("it is a file", / stays: it is no folder/) { |path, repo| FileUtils.rm_r("#{repo}/#{path}"); File.write("#{repo}/#{path}", "") }
clear("git doesn't ignore it", / stays: git doesn't ignore it/) { |path, repo| File.write("#{repo}/#{path[/\A[^\/]+/]}/.gitignore", "") }
clear("git tracks a file in it", / stays: git tracks something in it/) { |path, _, git| git["add", "-f", path] }
[[], [""], ["rust/target"], ["rust/target/ci-main"], ["blood/build/"], ["blood/../rust/target"], %w[blood/build rust/target/ci-main]].each { |args| clear("asked for #{args}", /::error::clear.sh removes blood\/build, rust/, args: args) }
at_once do
  [["check", FLOW], ["release", FLOW], ["build-and-test", CI]].each do |name, flow|
    steps = flow["jobs"][name]["steps"]
    wants = ["blood/build", *(name == "release" ? [] : ONCE)].map { |one| "blood/scripts/pack/clear.sh #{one} || true" }
    first, rest = steps[1, wants.size], steps[(1 + wants.size)..]
    ok("#{name}: right after the checkout it clears, before anything else", steps[0]["uses"].to_s.start_with?("actions/checkout") && first.map { |one| one["run"] } == wants && first.none? { |one| one.key?("if") } && rest.none? { |one| ONCE.any? { |once| one["run"].to_s.include?(once) } }, steps[0, 4])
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
  ok("it can only publish as a dry run", calls.size == 2 && calls.all? { |one| one.match?(/publish(-update)?\.sh --dry-run /) }, calls)
  uses = dry["steps"].map { |one| one["uses"] }.compact
  ok("it leaves no token in its checkout", uses == ["actions/checkout@v4"] && dry["steps"][0]["with"]["persist-credentials"] == false, dry["steps"][0])
  FLOW["jobs"].each do |name, job|
    blood = job["steps"].reject { |one| one["if"].to_s.include?("== 'rust'") }
    ours = blood.select { |one| one["if"].to_s.match?(/'blood'|steps\.blood/) }
    sum = blood.sum { |one| one["timeout-minutes"].to_i }
    ok("#{name}: each of Blood's steps has a limit, and the job's is at least 10 minutes more than their sum", ours.size > 2 && ours.all? { |one| one["timeout-minutes"] } && job["timeout-minutes"] >= sum + 10,
       "sum #{sum}, job #{job["timeout-minutes"]}", ours.reject { |one| one["timeout-minutes"] })
  end
  runs = Dir[*%w[blood/pack/* scripts/ci-*-plan.sh blood/scripts/pack/* blood/proofs/signtrial/**/* .github/workflows/rune-release.yml].map { |one| "#{ROOT}/#{one}" }] - [File.expand_path(__FILE__)]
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
    publish = flow["jobs"].select { |_, job| job["steps"].any? { |step| step["run"].to_s.gsub(/^\s*#.*/, "").match?(/(?<![\w-])(publish|promote)(-update|-release)?\.sh(?! --dry-run )/) } }.keys
    ok("  #{file == "rune-release.yml" ? "its release job alone publishes" : "it publishes nothing"}", publish == (file == "rune-release.yml" ? ["release"] : []), publish)
  end
  next unless on.key?("pull_request")
  at_once do
    from = ->(repo) { { "github.event_name" => "pull_request", "github.ref" => "refs/pull/5/merge", "github.repository" => "o/r", "github.event.pull_request.head.repo.full_name" => repo } }
    runs = ->(repo) { flow["jobs"].select { |_, job| !job["if"] || value(job["if"], from[repo]) }.keys }
    ok("  a pull request from a fork runs none of its jobs, one from here does", runs["somebody/r"].empty? && !runs["o/r"].empty?, runs["somebody/r"], runs["o/r"])
  end
end
at_once { ok("ci.yml can't write", CI["permissions"] == { "contents" => "read" } && CI["jobs"].values.none? { |job| job.key?("permissions") }, CI["permissions"]) }

# Copies of the app in rust/ that come late still get the build that their last signed file names, by its address.
at_once do
  ours = Dir[*%w[.github/workflows/* scripts/**/* rust/scripts/**/* blood/pack/* blood/scripts/**/*].map { |one| "#{ROOT}/#{one}" }].select { |one| File.file?(one) } - [File.expand_path(__FILE__)]
  gone = ours.select { |one| File.binread(one).match?(/release\s+delete|delete-asset|cleanup-tag|(-X|--method)[ =]?['"]?DELETE|push\s[^\n]*(--delete|\s-d\s|\s:refs)/n) }
  ok("no script of ours deletes a release, a file of one or a tag", ours.size > 50 && gone.empty?, ours.size, gone)
end

said = $all.map { "" }
todo = (0...$all.size).to_a
4.times.map { Thread.new { while (i = todo.shift) do Thread.current[:said] = said[i] = +""; $all[i].call end } }.each(&:join)
puts said
exit $failed
