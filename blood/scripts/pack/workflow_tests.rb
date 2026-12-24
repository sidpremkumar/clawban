#!/usr/bin/ruby
# Does what .github/workflows/rune-release.yml and ci.yml say, here, in a made-up repo: which jobs and steps run, in which order, and what is
# left when one fails. At the end, what holds for every workflow there is. The texts of the workflows and of the plan scripts are the real ones.
# All that they call is a stand-in that only notes that it was called, gh among them, so nothing is built, signed or uploaded.
# Usage: workflow_tests.rb
require "yaml"; require "json"; require "tmpdir"; require "fileutils"; require "open3"
ROOT = File.expand_path("../../..", __dir__)
TEXT = File.read("#{ROOT}/.github/workflows/rune-release.yml")
FLOW = YAML.load(TEXT)
CI = YAML.load_file("#{ROOT}/.github/workflows/ci.yml")
SHA1 = "0123456789ABCDEF0123456789ABCDEF01234567"
NAME = "Apple Development: Mara Muster (ABCDE12345)"
TEAM = "ZZZZZ99999"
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
    echo "#{name}|$PWD|${TMPDIR:-}|${CARGO_HOME:-}|${CARGO_TARGET_DIR:-}|${GH_CONFIG_DIR:-}|$HOME|${GH_TOKEN:-}|$(env | grep -c "a-token")" >>"$CALLS.env"
    case " $FAIL " in *" #{name} "*) case "#{name}" in certificate|trial|signed) knows=1 ;; *) knows="${PACK_SIGN:-}" ;; esac
      [ -z "$knows" ] || echo "#{NAME}: errSec, #{SHA1.downcase} and #{SHA1}" >&2; exit 3 ;; esac
    #{more}
  SH
  File.chmod(0o755, path)
end

# An `if` of a workflow, or a text with ${{ }}. What it doesn't know stops the test.
def value(text, known)
  code = text[/\A\s*\$\{\{(.*)\}\}\s*\z/m, 1] || text
  code = code.gsub(/'[^']*'|\b(?:github|needs|steps|runner)(?:\.[\w-]+)+/) { |one| (one.start_with?("'") ? one[1..-2] : known.fetch(one) { one.start_with?("steps.", "needs.", "github.event.") ? "" : raise(one) }).dump }
  code = code.gsub("always()", "true").gsub("cancelled()", "false")
  raise "what is #{code}" unless code.gsub(/"(?:[^"\\]|\\.)*"/, "").match?(/\A(?:[\s()!=&|]|true|false)*\z/)
  eval(code) # rubocop:disable Security/Eval
end

class World
  attr_reader :calls, :envs, :log, :jobs, :left, :notes, :signs, :temp
  def initialize(switch: nil, files: ["rust/crates/a.rs"], message: "Change", newest: "Built from `BASE`", labelled: false, event: "push", ref: "refs/heads/main", fails: "", letters: nil, flow: FLOW, from: "")
    # In /tmp, for the workflow takes no long path. The folder of a dry run has 13 letters more than this one of all runs.
    Dir.mktmpdir("flow", "/private/tmp") { |at| @temp = letters ? "#{at}/#{"x" * (letters - 14 - at.size)}" : "#{at}/temp"; run(File.realpath(at), switch, files, message, newest, labelled, event, ref, fails, flow, from) }
  end

  def git(*args)
    Open3.capture2e("git", "-C", @repo, "-c", "user.name=Mara", "-c", "user.email=mara@example.invalid", "-c", "commit.gpgsign=false", *args).then { |out, done| done.success? ? out.strip : raise(out) }
  end


  def run(at, switch, files, message, newest, labelled, event, ref, fails, flow, from)
    @at, @repo = at, "#{at}/repo"
    FileUtils.mkdir_p(%W[#{@repo}/scripts #{@repo}/blood/pack #{at}/bin #{at}/home/.cargo/bin #{@temp}])
    %w[ci-release-plan.sh ci-promote-plan.sh].each { |one| FileUtils.cp("#{ROOT}/scripts/#{one}", "#{@repo}/scripts/") }
    stand_in("#{@repo}/rust/scripts/check.sh", "rust-check")
    stand_in("#{@repo}/scripts/rune/publish-update.sh", "rust-publish")
    stand_in("#{@repo}/scripts/rune/promote-release.sh", "rust-promote")
    stand_in("#{@repo}/rust/scripts/signing-identity.sh", "certificate", "echo #{SHA1}")
    # Some folders of the real one can't be written, so they don't go by themselves.
    stand_in("#{@repo}/blood/pack/toolchain.sh", "toolchain", 'mkdir -p "$1/bin" "$1/shut" && touch "$1/shut/it" && printf "#!/bin/bash\n" >"$1/bin/blood" && chmod 755 "$1/bin/blood" && chmod 555 "$1/shut"')
    stand_in("#{@repo}/blood/scripts/check.sh", "blood-check", 'command -v blood >/dev/null || exit 9')
    stand_in("#{@repo}/blood/pack/publish.sh", "blood-publish", 'echo "BLOOD=$BLOOD PACK_SIGN=${PACK_SIGN:-}" >>"$CALLS.sign"')
    stand_in("#{@repo}/blood/pack/promote.sh", "blood-promote")
    stand_in("#{@repo}/blood/proofs/signtrial/trial.sh", "trial", "echo 'Authority=#{NAME}'; case \" $FAIL \" in *' no-answer '*) echo 'NO ANSWER'; exit 10 ;; *' no-words '*) ;; *) echo 'ANSWER: it loads without the entitlement' ;; esac")
    stand_in("#{@repo}/blood/scripts/pack/signed.sh", "signed")
    stand_in("#{at}/bin/rustup", "rustup", '[ "$1 $2" != "toolchain list" ] || case " $FAIL " in *" no-rust "*) echo stable-aarch64 ;; *) echo 1.99.0-aarch64-apple-darwin ;; esac')
    stand_in("#{at}/bin/cargo", "cargo")
    stand_in("#{at}/bin/gh", "gh", <<~'SH')
      jq="" from=""
      for ((i = 1; i <= $#; i++)); do [ "${!i}" != --jq ] || { i=$((i + 1)); jq="${!i}"; }; done
      case "$*" in *releases/latest*) from=latest ;; "pr list"*) from=pulls ;; "release view"*) from=view ;; *releases*) from=releases ;; *) exit 8 ;; esac
      jq -r "$jq" "$CALLS.$from"
    SH
    File.write("#{@repo}/rust/rust-toolchain.toml", "[toolchain]\nchannel = \"1.99.0\"\n")
    File.write("#{@repo}/project.yml", "settings:\n  CODE_SIGN_IDENTITY: \"#{NAME}\"\n  DEVELOPMENT_TEAM: #{TEAM}\n")
    git("init", "-q", "-b", "main"); git("add", "-A"); git("commit", "-qm", "Base")
    base = git("rev-parse", "HEAD")
    File.write("#{@repo}/blood/pack/switch", switch) if switch
    files.each { |one| FileUtils.mkdir_p("#{@repo}/#{File.dirname(one)}"); File.write("#{@repo}/#{one}", "changed\n") }
    git("add", "-A"); git("commit", "-q", "--allow-empty", "-m", message)
    @head = git("rev-parse", "HEAD")
    calls = "#{at}/calls"
    FileUtils.touch([calls, "#{calls}.env", "#{calls}.sign"])
    release = ->(body) { { tag_name: "v0.1.2", draft: false, html_url: "u", body: body.gsub("BASE", base) } }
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
    @calls = File.readlines(calls, chomp: true).reject { |one| one.start_with?("gh ", "rustup ") }.map(&:strip)
    @notes = File.readlines(calls, chomp: true)
    @envs = File.readlines("#{calls}.env", chomp: true).map { |one| one.split("|", -1) }
    @signs = File.read("#{calls}.sign").strip
    @left = Dir.children(@temp)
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
BLOOD = %w[toolchain blood-check toolchain blood-publish]
def case_of(what, wants, jobs: nil, good: true, **how, &more)
  at_once { look_at(what, wants, jobs, good, World.new(**how), &more) }
end

def look_at(what, wants, jobs, good, w)
  ok(what, w.names == wants && w.left.empty? && w.good? == good && (jobs.nil? || w.jobs == jobs) && !w.secret?,
     "called: #{w.calls.join("; ")}", "wanted: #{wants.join("; ")}", "jobs: #{w.jobs}, good: #{w.good?}, left: #{w.left}, names the certificate: #{w.secret?}", w.log)
  yield w if block_given?
end

# A push to main.
[nil, "off\n", "", "On\n", "on off\n", "\"on\"\n"].each { |is| case_of("switch #{is.inspect}: a change in rust/ gives today's beta", RUST, switch: is) }
case_of("off: a change in blood/ builds nothing", %w[rust-check], switch: "off\n", files: ["blood/mac/main.blood"])
case_of("on: a change in blood/ gives Blood's", BLOOD, switch: "on\n", files: ["blood/mac/main.blood"])
case_of("the merge that turns it on does, too", BLOOD, switch: "on\n", files: [])
case_of("off, and a PR with the label: today's beta and release", RUST + %w[rust-promote], switch: "off\n", labelled: true)
case_of("off, only the label: no beta, today's release", %w[rust-check rust-promote], switch: "off\n", files: ["README.md"], labelled: true)
case_of("on, and a PR with the label: Blood's beta and release", BLOOD + %w[blood-promote], switch: "on\n", files: ["blood/mac/main.blood"], labelled: true)
case_of("off, and the newest is Blood's: nothing is released", %w[rust-check], switch: "off\n", files: ["README.md"], labelled: true, newest: "It\r\nApp: blood\r\nBuilt from `BASE`\r\n", good: false)
case_of("  words that only look like it don't stop it", %w[rust-check rust-promote], switch: "off\n", files: ["README.md"], labelled: true, newest: "Not App: blood\nBuilt from `BASE`")
%w[toolchain blood-check blood-publish].each_with_index do |one, i|
  case_of("on, #{one} fails: nothing after it", [BLOOD[0, 1], BLOOD[0, 2], BLOOD][i], switch: "on\n", files: ["blood/mac/main.blood"], labelled: true, fails: one, good: false)
end

# "Run workflow".
DRY = %w[toolchain cargo certificate trial signed blood-publish]
case_of("Run workflow, off: today's dry run alone", %w[rust-publish], jobs: ["dry-run"], switch: "off\n", event: "workflow_dispatch")
["refs/heads/main", "refs/heads/some/branch"].each do |ref|
  case_of("Run workflow, on, #{ref}: Blood's dry run alone", DRY, jobs: ["dry-run"], switch: "on\n", event: "workflow_dispatch", ref: ref) do |w|
    ok("  it calls no gh, and no step sees a token", w.notes.none? { |one| one.start_with?("gh ") } && w.envs.all? { |one| one[7] == "" && one[8] == "0" }, w.notes, w.envs)
    ok("  it uploads nothing and says so to the script", w.calls.last.start_with?("blood-publish --dry-run --out #{w.temp}/blood.") && w.calls.last.end_with?("--team #{TEAM}"), w.calls.last)
    inside = w.envs.reject { |one| one[0] == "rustup" }.all? { |one| one[1..5].all? { |at| at.start_with?("#{w.temp}/blood.") } && one[6].end_with?("/home") }
    ok("  all of it works in the folder of the run, with the user's own HOME", inside, w.envs)
    ok("  it asks rustup for a list and installs nothing", w.notes.grep(/^rustup/) == ["rustup toolchain list"], w.notes)
    ok("  the trial, the engine's rule and the dry run get the certificate, and Blood is the run's own",
       w.calls[3, 2] == ["trial #{SHA1}", "signed #{SHA1} #{TEAM}"] && w.signs.match?(%r{\ABLOOD=#{w.temp}/blood\.\w+/blood/bin/blood PACK_SIGN=#{SHA1}\z}), w.calls, w.signs)
    ok("  the log says kind and team", w.log.include?("Apple Development, team #{TEAM}") && w.log.include?("Authority=(the certificate)"), w.log)
  end
end
DRY[0..2].each_with_index { |one, i| case_of("#{one} fails: nothing after it, and nothing is left", DRY[0..i], jobs: ["dry-run"], switch: "on\n", event: "workflow_dispatch", fails: one, good: false) }
# With the certificate found, each of the three that need it runs. The job fails all the same, and what runs last is still a dry run.
["trial", "no-answer", "no-words", "signed", "trial signed", "no-answer signed blood-publish", "blood-publish"].each do |fails|
  case_of("#{fails}, of the last three: all of them run, the job fails and nothing is left", DRY, jobs: ["dry-run"], switch: "on\n", event: "workflow_dispatch", fails: fails, good: false) do |w|
    ok("  and it uploads nothing", w.calls.last.start_with?("blood-publish --dry-run --out #{w.temp}/blood.") && w.notes.none? { |one| one.start_with?("gh ") }, w.notes)
  end
end
case_of("the pinned Rust isn't there: nothing is installed", [], switch: "on\n", event: "workflow_dispatch", fails: "no-rust", good: false)

case_of("the folder's path has 75 letters: all of it runs", DRY, jobs: ["dry-run"], switch: "on\n", event: "workflow_dispatch", letters: 75)
case_of("it has 76, too many for a socket: nothing runs", [], jobs: ["dry-run"], switch: "on\n", event: "workflow_dispatch", letters: 76, good: false)

# A pull request, and ci.yml by hand.
CHECKS = %w[rust-check toolchain blood-check]
def pull(what, wants, **how, &more)
  case_of("pull request: #{what}", wants, flow: CI, event: "pull_request", ref: "refs/pull/5/merge", from: "o/r", **how, &more)
end
pull("both checks, and Blood's looks at what the PR changes", CHECKS, jobs: ["build-and-test"]) do |w|
  ok("  it gets the base", w.calls.last == "blood-check --base HEAD^1", w.calls)
  ok("  no step sees a token, and none calls gh", w.envs.all? { |one| one[7] == "" && one[8] == "0" } && w.notes.none? { |one| one.start_with?("gh ") }, w.envs)
end
pull("the same when only a text changes", CHECKS, files: ["README.md"])
pull("the Rust check fails: Blood's runs all the same, and the job fails", CHECKS, fails: "rust-check", good: false)
pull("Blood can't be fetched: its check doesn't run, and the job fails", CHECKS[0, 2], fails: "toolchain", good: false)
pull("Blood's check fails: the job does, and nothing is left", CHECKS, fails: "blood-check", good: false)
pull("one from a fork runs nothing", [], jobs: [], from: "somebody/r")
case_of("ci.yml by hand: both, and all of Blood's steps", CHECKS, flow: CI, event: "workflow_dispatch", jobs: ["build-and-test"]) { |w| ok("  it gets --all", w.calls.last == "blood-check --all", w.calls) }
at_once do
  job = CI["jobs"]["build-and-test"]
  ok("ci.yml has one job, with the name that main requires", CI["jobs"].keys == ["build-and-test"] && !job.key?("name"), CI["jobs"].keys)
  sum = job["steps"].sum { |one| one["timeout-minutes"].to_i }
  ok("  its limit is at least 10 minutes more than its steps' together", job["timeout-minutes"] >= sum + 10, "sum #{sum}, job #{job["timeout-minutes"]}")
  ok("  it has the base of the PR in its checkout", job["steps"][0]["with"]["fetch-depth"] == 2, job["steps"][0])
end

# What holds for every workflow. The repo is public, and what a fork sends would run on somebody's own Mac.
OWN = { "github.repository" => "o/r", "github.event_name" => "pull_request", "github.ref" => "refs/pull/5/merge" }
def faults(name, text)
  flow, out = YAML.load(text), []
  on, code = flow[true] || flow["on"], text.lines.reject { |one| one.strip.start_with?("#") }.join
  on = Array(on).to_h { |one| [one, nil] } unless on.is_a?(Hash)
  out << "starts by something else" unless (on.keys - %w[push pull_request workflow_dispatch]).empty?
  out << "a push elsewhere than to main starts it" if on.key?("push") && on["push"] != { "branches" => ["main"] }
  runs = ->(job, from) { on.key?("pull_request") && (job["if"].nil? || value(job["if"].to_s, OWN.merge("github.event.pull_request.head.repo.full_name" => from))) }
  flow["jobs"].each do |key, job|
    out << "#{key} runs for a fork" if runs[job, "somebody/r"]
    out << "#{key} runs elsewhere" unless job["runs-on"] == %w[self-hosted clawban-build-mac]
    may = job["permissions"] || flow["permissions"]
    # Without a word about it, the repo's settings decide.
    out << "#{key} doesn't say what its token may do" unless may
    out << "#{key} may write for a pull request" if runs[job, "o/r"] && may && (!may.is_a?(Hash) || may.value?("write"))
  end
  out << "publishes the Mac app" if name != "rune-release.yml" && code.match?(/(?:publish|promote)[\w-]*\.sh/)
  out << "uploads the iPhone app" if name != "ios.yml" && code.include?("testflight.sh")
  out << "has a switch outside the repo" if code.match?(/\bvars\b/)
  out
end
at_once do
  all = Dir["#{ROOT}/.github/workflows/*"].to_h { |one| [File.basename(one), File.read(one)] }
  ok("there are three workflows", all.keys.sort == %w[ci.yml ios.yml rune-release.yml], all.keys)
  # ios.yml is changed together with the iPhone app.
  known = { "ios.yml" => ["build doesn't say what its token may do"] }
  all.each { |name, text| ok("#{name} keeps to what holds for all", faults(name, text) == known.fetch(name, []), faults(name, text)) }
  ci = all["ci.yml"]
  guard = ci[/^    if: github.*\n/]
  [["without the look at forks", guard, "", "build-and-test runs for a fork"], ["with another one", "== github.repository", "!= ''", "build-and-test runs for a fork"],
   ["for a fork's PR with the repo's own rights", "  pull_request:\n", "  pull_request_target:\n", "starts by something else"], ["on GitHub's own Macs", "[self-hosted, clawban-build-mac]", "macos-15", "build-and-test runs elsewhere"],
   ["with a token that writes", "contents: read", "contents: write", "build-and-test may write for a pull request"], ["with one for everything", "permissions:\n  contents: read\n", "permissions: write-all\n", "build-and-test may write for a pull request"],
   ["with a push anywhere", "on:\n", "on:\n  push:\n", "a push elsewhere than to main starts it"], ["that publishes", "rust/scripts/check.sh\n\n", "blood/pack/publish.sh\n\n", "publishes the Mac app"],
   ["that uploads", "rust/scripts/check.sh\n\n", "scripts/testflight.sh\n\n", "uploads the iPhone app"], ["with a switch elsewhere", "rust/scripts/check.sh\n\n", "rust/scripts/check.sh ${{ vars.HOW }}\n\n", "has a switch outside the repo"]].each do |what, from, to, says|
    other = ci.sub(from) { to }
    found = faults("ci.yml", other)
    ok("  a ci.yml #{what} is told", other != ci && found.include?(says), found)
  end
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

said = $all.map { "" }
todo = (0...$all.size).to_a
4.times.map { Thread.new { while (i = todo.shift) do Thread.current[:said] = said[i] = +""; $all[i].call end } }.each(&:join)
puts said
exit $failed
