#!/usr/bin/ruby
# For the signing trial alone, as the workflow on this branch. Does what .github/workflows/rune-release.yml says, here, in a made-up repo: which jobs and steps run, in which order, and what is left when one
# fails. The texts of the workflow and of the plan scripts are the real ones. All that they call is a stand-in that only notes that it was called,
# gh among them, so nothing is built, signed or uploaded. Usage: workflow_tests.rb
require "yaml"; require "json"; require "tmpdir"; require "fileutils"; require "open3"
ROOT = File.expand_path("../../..", __dir__)
TEXT = File.read("#{ROOT}/.github/workflows/rune-release.yml")
FLOW = YAML.load(TEXT)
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

class World
  attr_reader :calls, :envs, :log, :jobs, :left, :notes, :signs, :temp
  def initialize(switch: nil, files: ["rust/crates/a.rs"], message: "Change", newest: "Built from `BASE`", labelled: false, event: "push", ref: "refs/heads/main", fails: "", letters: nil)
    # In /tmp, for the workflow takes no long path. The folder of a dry run has 13 letters more than this one of all runs.
    Dir.mktmpdir("flow", "/private/tmp") { |at| @temp = letters ? "#{at}/#{"x" * (letters - 14 - at.size)}" : "#{at}/temp"; run(File.realpath(at), switch, files, message, newest, labelled, event, ref, fails) }
  end

  def git(*args)
    Open3.capture2e("git", "-C", @repo, "-c", "user.name=Mara", "-c", "user.email=mara@example.invalid", "-c", "commit.gpgsign=false", *args).then { |out, done| done.success? ? out.strip : raise(out) }
  end


  def run(at, switch, files, message, newest, labelled, event, ref, fails)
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
    stand_in("#{@repo}/blood/proofs/signtrial/trial.sh", "trial", "echo 'Authority=#{NAME}'; case \" $FAIL \" in *' no-answer '*) echo 'NO ANSWER'; exit 10 ;; *' no-words '*) ;; *) for one in pair.zip SHA256SUMS; do echo it >\"$TRIAL_PAIR/$one\"; done ;; esac")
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
    @github = { "github.event_name" => event, "github.ref" => ref, "github.token" => "a-token", "github.repository" => "o/r", "github.workspace" => @repo, "runner.temp" => @temp }
    @outer = { "PATH" => "#{at}/bin:/usr/bin:/bin:/usr/sbin:/sbin:#{File.dirname(`which jq`.strip)}", "HOME" => "#{at}/home", "CALLS" => calls, "FAIL" => fails, "RUNNER_TEMP" => @temp,
               "GITHUB_WORKSPACE" => @repo, "GITHUB_REPOSITORY" => "o/r", "GITHUB_SHA" => @head, "GITHUB_STEP_SUMMARY" => "#{at}/summary" }
    @log, @jobs, @ended = +"", [], {}
    FLOW["jobs"].each { |name, job| run_job(name, job) }
    @calls = File.readlines(calls, chomp: true).reject { |one| one.start_with?("gh ", "rustup ") }.map(&:strip)
    @notes = File.readlines(calls, chomp: true)
    @envs = File.readlines("#{calls}.env", chomp: true).map { |one| one.split("|", -1) }
    @signs = File.read("#{calls}.sign").strip
    @left = Dir.children(@temp)
  end
  # An `if` of the workflow, or a text with ${{ }}. What it doesn't know stops the test.
  def value(text, known)
    code = text[/\A\s*\$\{\{(.*)\}\}\s*\z/m, 1] || text
    code = code.gsub(/'[^']*'|\b(?:github|needs|steps|runner)(?:\.[\w-]+)+/) { |one| (one.start_with?("'") ? one[1..-2] : known.fetch(one) { one.start_with?("steps.", "needs.", "github.event.") ? "" : raise(one) }).dump }
    code = code.gsub("always()", "true").gsub("cancelled()", "false")
    raise "what is #{code}" unless code.gsub(/"(?:[^"\\]|\\.)*"/, "").match?(/\A(?:[\s()!=&|]|true|false)*\z/)
    eval(code) # rubocop:disable Security/Eval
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
      # GitHub's own upload: which files of which folder it would keep, and under which rules.
      if step["uses"].to_s.include?("upload")
        with = step["with"].to_h { |key, text| [key, fill({ key => text }, known)[key]] }
        there = with["path"].lines(chomp: true)
        File.write(@outer["CALLS"], "upload #{there.map { |one| File.file?(one) ? one : "MISSING #{one}" }.join(" ")}\n", mode: "a")
        (good = false) if @outer["FAIL"].split.include?("upload")
        next
      end
      next unless step["run"]
      out, add = "#{@at}/out#{i}", "#{@at}/path#{i}"
      File.write(out, ""); File.write(add, "")
      env = @outer.merge(fill(job["env"], known), fill(step["env"], known), "GITHUB_OUTPUT" => out, "GITHUB_PATH" => add)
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

def case_of(what, wants, jobs: nil, good: true, **how, &more)
  at_once { look_at(what, wants, jobs, good, World.new(**how), &more) }
end

def look_at(what, wants, jobs, good, w)
  ok(what, w.names == wants && w.left.empty? && w.good? == good && (jobs.nil? || w.jobs == jobs) && !w.secret?,
     "called: #{w.calls.join("; ")}", "wanted: #{wants.join("; ")}", "jobs: #{w.jobs}, good: #{w.good?}, left: #{w.left}, names the certificate: #{w.secret?}", w.log)
  yield w if block_given?
end

# "Run workflow" on this branch.
PAIR = %w[toolchain cargo certificate trial upload]
BRANCH = "refs/heads/clawban/blood-signing-pair"
case_of("Run workflow: the pair is made and kept", PAIR, jobs: ["pair"], event: "workflow_dispatch", ref: BRANCH) do |w|
  ok("  it calls no gh, and no step sees a token", w.notes.none? { |one| one.start_with?("gh ") } && w.envs.all? { |one| one[7] == "" && one[8] == "0" }, w.notes, w.envs)
  ok("  it keeps the zip and its sum, out of the folder of the run, and nothing else", w.calls.last.match?(%r{\Aupload (#{w.temp}/blood\.\w+)/pair/pair\.zip \1/pair/SHA256SUMS\z}), w.calls.last)
  inside = w.envs.reject { |one| one[0] == "rustup" }.all? { |one| one[1..5].all? { |at| at.start_with?("#{w.temp}/blood.") } && one[6].end_with?("/home") }
  ok("  all of it works in the folder of the run, with the user's own HOME", inside, w.envs)
  ok("  it asks rustup for a list and installs nothing", w.notes.grep(/^rustup/) == ["rustup toolchain list"], w.notes)
  ok("  only the trial gets the certificate", w.calls.grep(/#{SHA1}/) == ["trial #{SHA1}"], w.calls)
  ok("  the log says kind and team", w.log.include?("Apple Development, team #{TEAM}") && w.log.include?("Authority=(the certificate)"), w.log)
end
PAIR.each_with_index { |one, i| case_of("#{one} fails: nothing after it, and nothing is left", PAIR[0..i], jobs: ["pair"], event: "workflow_dispatch", ref: BRANCH, fails: one, good: false) }
case_of("the pinned Rust isn't there: nothing is installed", [], event: "workflow_dispatch", ref: BRANCH, fails: "no-rust", good: false)
[["push", "refs/heads/main"], ["push", BRANCH], ["workflow_dispatch", "refs/heads/main"], ["workflow_dispatch", "refs/heads/other"], ["pull_request", BRANCH], ["schedule", BRANCH]].each do |event, ref|
  case_of("#{event} on #{ref}, also with the label: no job", [], jobs: [], event: event, ref: ref, switch: "on\n", labelled: true)
end

# What GitHub reads and no step does.
at_once do
  ok("it starts by hand, and by nothing else", (FLOW[true] || FLOW["on"]) == { "workflow_dispatch" => nil }, FLOW[true])
  ok("it is one job, and that may only read", FLOW["jobs"].keys == ["pair"] && FLOW["permissions"] == { "contents" => "read" } && FLOW["jobs"]["pair"]["permissions"] == { "contents" => "read" } && !FLOW["jobs"]["pair"].key?("env"), FLOW["jobs"].keys)
  steps = FLOW["jobs"]["pair"]["steps"]
  ok("no step publishes, promotes, calls gh or knows a token", !steps.to_s.match?(/publish|promote|release|\bgh (?!"\$)|github\.token|secrets\.|GH_TOKEN/i), steps)
  ok("it leaves no token in its checkout", steps[0]["uses"] == "actions/checkout@v4" && steps[0]["with"]["persist-credentials"] == false, steps[0])
  kept = steps.select { |one| one["uses"] }.drop(1)
  ok("one upload, by GitHub's own action at a full commit, for one day, and nothing if a file is missing",
     kept.size == 1 && kept[0]["uses"].match?(%r{\Aactions/upload-artifact@\h{40}\z}) && kept[0]["with"].slice("name", "retention-days", "if-no-files-found") == { "name" => "signing-pair", "retention-days" => 1, "if-no-files-found" => "error" } && !kept[0].key?("if"), kept)
  sum = steps.sum { |one| one["timeout-minutes"].to_i }
  ok("each step has a limit, and the job's is at least 8 minutes more than their sum", steps.drop(2).all? { |one| one["timeout-minutes"] } && FLOW["jobs"]["pair"]["timeout-minutes"] >= sum + 8, sum)
end

said = $all.map { "" }
todo = (0...$all.size).to_a
4.times.map { Thread.new { while (i = todo.shift) do Thread.current[:said] = said[i] = +""; $all[i].call end } }.each(&:join)
puts said
exit $failed
