#!/usr/bin/ruby
# Does what .github/workflows/release.yml, ci.yml and ios.yml say, here, in a made-up repo: which jobs and steps run, in which order, and what is left
# when one fails. At the end, what holds for every workflow there is. The texts of the workflows and of the plan scripts are the real ones. All that they call is a stand-in that only notes that it was called,
# gh among them, so nothing is built, signed or uploaded. Usage: workflow_tests.rb
require "yaml"; require "json"; require "tmpdir"; require "fileutils"; require "open3"; require "digest/sha2"
# Loaded here, before the tests run side by side: Ruby 2.6 loads Digest::SHA256 at its first use, and two threads at once break it
# ("Digest::Base cannot be directly inherited").
Digest::SHA256
ROOT = File.expand_path("../../..", __dir__)
TEXT, IOS_TEXT = %w[release ios].map { |one| File.read("#{ROOT}/.github/workflows/#{one}.yml") }
FLOW = YAML.load(TEXT)
CI, IOS, SAN, SLOW = %w[ci ios sanitizers slow].map { |one| YAML.load_file("#{ROOT}/.github/workflows/#{one}.yml") }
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

# program PATH TEXT: a program of a world's, as a link to one file of that text that all worlds share. macOS looks at a program's file the first
# time it starts, for up to a second on a busy Mac, and a new copy is a new file to it: with a link that is once for all worlds. What a world writes
# at a program's place is a file of its own, and the end looks that none of these changed.
PROGRAMS = Dir.mktmpdir("programs", "/private/tmp")
at_exit { FileUtils.rm_rf(PROGRAMS) }
SHARED = Mutex.new
def program(path, text)
  one = "#{PROGRAMS}/#{Digest::SHA256.hexdigest(text)}"
  SHARED.synchronize { File.exist?(one) || (File.write("#{one}.new", text); File.chmod(0o755, "#{one}.new"); File.rename("#{one}.new", one)) }
  FileUtils.mkdir_p(File.dirname(path)); FileUtils.rm_f(path); File.link(one, path)
end

# What a world writes where a program of it may be: a file of its own.
def write(path, text)
  FileUtils.mkdir_p(File.dirname(path)); FileUtils.rm_f(path); File.write(path, text)
end

# A stand-in: notes its name and what it was given. With its name in FAIL it fails. One that was given a certificate says it then, as codesign does.
def stand_in(path, name, more = "")
  program(path, <<~SH)
    #!/bin/bash
    all="$*"; echo "#{name} ${all//$'\n'/\\n}" >>"$CALLS"
    echo "#{name}|$PWD|${TMPDIR:-}|${GH_CONFIG_DIR:-}|$HOME|${GH_TOKEN:-}|$(env | grep -c "a-token")" >>"$CALLS.env"
    case " $FAIL " in *" #{name} "*) case "#{name}" in certificate|trial|signed) knows=1 ;; *) knows="${PACK_SIGN:-}" ;; esac
      [ -z "$knows" ] || echo "#{NAME}: errSec, #{SHA1.downcase} and #{SHA1}" >&2; exit 3 ;; esac
    #{more}
  SH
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
  attr_reader :calls, :envs, :log, :summary, :jobs, :left, :notes, :signs, :temp, :builds, :main, :parents
  def initialize(files: ["blood/mac/main.blood"], message: "Change", newest: "Built from `BASE`", labelled: false, event: "push", ref: "refs/heads/main", fails: "", letters: nil, room: [NEEDS], flow: FLOW, from: "", moved: {}, force: "", sent: nil, green: :base, base: "main", bundle: "", others: [], own: nil, changes: [], waits: [], beta_feed: ["appcast.xml"])
    @moved, @force, @sent, @base, @bundle, @others, @own, @changes, @green, @waits, @beta_feed = moved, force, sent, base, bundle, others, own, changes, green, waits, beta_feed
    # In /tmp, for the workflow takes no long path. The folder of a dry run has 13 letters more than this one of all runs.
    # What stays in HOME, as the checks' Bloods in what is kept, has folders that can't be written, as toolchain.sh's stand-in makes them: they are
    # made writable again before the folder goes.
    Dir.mktmpdir("flow", "/private/tmp") do |at|
      @temp = letters ? "#{at}/#{"x" * (letters - 14 - at.size)}" : "#{at}/temp"
      run(File.realpath(at), files, message, newest, labelled, event, ref, fails, room, flow, from)
    ensure
      system("chmod", "-R", "u+w", at)
    end
  end

  def git(*args)
    Open3.capture2e("git", "-C", @repo, "-c", "user.name=Mara", "-c", "user.email=mara@example.invalid", "-c", "commit.gpgsign=false", *args).then { |out, done| done.success? ? out.strip : raise(out) }
  end


  def run(at, files, message, newest, labelled, event, ref, fails, room, flow, from)
    @at, @repo = at, "#{at}/repo"
    FileUtils.mkdir_p(%W[#{@repo}/scripts #{@repo}/blood/pack #{at}/bin #{at}/home #{@temp}])
    %w[ci-release-plan.sh ci-promote-plan.sh ci-ios-plan.sh ci-bundle.sh ci-blood.sh].each { |one| program("#{@repo}/scripts/#{one}", File.read("#{ROOT}/scripts/#{one}")) }
    stand_in("#{@repo}/blood/pack/certificate.sh", "certificate", "echo #{SHA1}")
    # Some folders of the real one can't be written, so they don't go by themselves.
    stand_in("#{@repo}/blood/pack/toolchain.sh", "toolchain", 'mkdir -p "$1/bin" "$1/shut" && touch "$1/shut/it" && printf "#!/bin/bash\n" >"$1/bin/blood" && chmod 755 "$1/bin/blood" && chmod 555 "$1/shut"')
    # With check-N in FAIL it fails on a tree that has PR N.
    stand_in("#{@repo}/blood/scripts/check.sh", "check", "command -v blood >/dev/null || exit 9; for n in $FAIL; do [ \"${n#check-}\" = \"$n\" ] || [ ! -e \"blood/others/${n#check-}\" ] || exit 3; done; #{BUILDS}")
    stand_in("#{@repo}/blood/pack/publish.sh", "publish", 'echo "BLOOD=$BLOOD PACK_SIGN=${PACK_SIGN:-}" >>"$CALLS.sign"; [ ! -e blood/build/pack ] || echo "publish found an old build"; ' + BUILDS)
    stand_in("#{@repo}/blood/pack/promote.sh", "promote")
    # The two that make the iPhone app note where they look for Blood's packages.
    { "blood/ios/app/build.sh" => "iphone", "scripts/testflight.sh" => "upload" }.each do |one, name|
      stand_in("#{@repo}/#{one}", name, 'command -v blood >/dev/null || exit 9; echo "${BLOOD_PACKAGES:-} wait=${NO_WAIT:-}" >>"$CALLS.sign"; echo "TestFlight: sent"; ' + BUILDS)
    end
    stand_in("#{at}/bin/xcodegen", "xcodegen")
    stand_in("#{@repo}/blood/scripts/pack/signtrial/trial.sh", "trial", "echo 'Authority=#{NAME}'; case \" $FAIL \" in *' no-answer '*) echo 'NO ANSWER'; exit 10 ;; *' no-words '*) ;; *) echo 'ANSWER: it loads without the entitlement' ;; esac")
    stand_in("#{@repo}/blood/scripts/pack/signed.sh", "signed", 'echo "note  an engine signed for team $2, by $1"')
    %w[space.sh clear.sh].each { |one| program("#{@repo}/blood/scripts/pack/#{one}", File.read("#{ROOT}/blood/scripts/pack/#{one}")) }
    File.write("#{@repo}/blood/.gitignore", "/build/\n")
    program("#{@repo}/blood/scripts/facts.py", File.read("#{ROOT}/blood/scripts/facts.py")); File.write("#{@repo}/blood/workspace.blood", "Workspace { toolchain: \"1\" }\n")
    # What is free, first and once Blood was checked.
    stand_in("#{at}/bin/df", "df", "free='#{room[0]}'; ! grep -q ^check \"$CALLS\" || free='#{room[-1]}'; printf 'Filesystem 1024-blocks Used Available Capacity Mounted on\\n/dev/disk1 9 9 %s 9%% /\\n' \"$free\"")
    stand_in("#{at}/bin/gh", "gh", <<~'SH')
      jq="" from=""
      for ((i = 1; i <= $#; i++)); do [ "${!i}" != --jq ] || { i=$((i + 1)); jq="${!i}"; }; done
      # What ci.yml asks: the open PRs, a PR's files, a head's checks and its runs. Each check it makes gets the next number, from 71.
      case "$*" in "api --paginate repos/o/r/pulls?"*) from=open ;; "api --paginate repos/o/r/pulls/"*/files*) from=files ;;
        "api repos/o/r/actions/workflows/ci.yml/runs?status=queued&"*) from=waits ;; "api repos/o/r/actions/workflows/ci.yml/runs?status="*) from=noflows ;;
        "api repos/o/r/actions/runs?head_sha="*) from="flows-$(sed 's#.*head_sha=\([0-9a-f]*\).*#\1#' <<<"$*")"; [ -e "$CALLS.$from" ] || from=noflows ;;
        "api repos/o/r/actions/workflows/release.yml/runs?branch=main&event=push&status=success&per_page=1 "*) from=green ;;
        "api repos/o/r/commits/"*/check-runs*) from="runs-$(sed 's#.*/commits/\([0-9a-f]*\)/.*#\1#' <<<"$*")"; [ -e "$CALLS.$from" ] || from=none ;;
        "api -X POST repos/o/r/check-runs "*) echo "{\"id\": $((70 + $(grep -c '^gh api -X POST' "$CALLS")))}" | jq -r "$jq"; exit ;;
        "api -X PATCH "* | "workflow run "*) exit ;; esac
      [ -n "$from" ] || case "$*" in *releases/latest*) from=latest ;; *releases/tags/beta-feed*) from=beta_feed ;; "pr list"*) from=pulls ;; "release view"*) from=view ;; *releases*) from=releases ;; *) exit 8 ;; esac
      jq -r "$jq" "$CALLS.$from"
    SH
    File.write("#{@repo}/project.yml", "settings:\n  CODE_SIGN_IDENTITY: \"#{NAME}\"\n  DEVELOPMENT_TEAM: #{TEAM}\n")
    @moved.each_key { |one| write("#{@repo}/#{one}", "the same\n" * 9) }
    git("init", "-q", "-b", "main"); git("add", "-A"); git("commit", "-qm", "Base")
    base = git("rev-parse", "HEAD")
    files.each { |one| write("#{@repo}/#{one}", "changed\n") }
    @moved.each { |one, to| to ? (FileUtils.mkdir_p("#{@repo}/#{File.dirname(to)}"); File.rename("#{@repo}/#{one}", "#{@repo}/#{to}")) : File.delete("#{@repo}/#{one}") }
    git("add", "-A"); git("commit", "-q", "--allow-empty", "-m", message)
    @head = git("rev-parse", "HEAD")
    # For ci.yml: the checkout is of the PR, main is where it began, and origin is the repo itself. Other PRs are each a commit of their own on main.
    if flow == CI
      git("checkout", "-q", "--detach"); git("update-ref", "refs/heads/main", base); git("update-ref", "refs/heads/#{@base}", base)
      git("remote", "add", "origin", @repo); git("config", "uploadpack.allowAnySHA1InWant", "true")
      # One with `writes` writes that text into that file too, as a PR that conflicts with #5 when it is one of the files that #5 changes.
      @others = @others.map do |one|
        git("checkout", "-q", "--detach", base); FileUtils.mkdir_p("#{@repo}/blood/others"); File.write("#{@repo}/blood/others/#{one[:number]}", "#{one[:number]}\n")
        one[:writes].to_h.each { |file, text| write("#{@repo}/#{file}", text) }
        git("add", "-A"); git("commit", "-qm", "PR #{one[:number]}")
        one.merge(sha: git("rev-parse", "HEAD"))
      end
      git("checkout", "-q", "--detach", @head)
    end
    # The last upload was of this commit, which is a moment old.
    git("tag", "ios-build-1", @sent) if @sent
    # A cancelled run of another branch left the first there, and the run before the others, of which one isn't Blood's.
    FileUtils.mkdir_p("#{@repo}/blood/rules"); File.write("#{@repo}/#{LEFT}", "")
    ["blood/build/pack/programs", "blood/build/sparkle", "build/other"].each { |one| FileUtils.mkdir_p("#{@repo}/#{one}"); File.write("#{@repo}/#{one}/old", "") }
    calls = "#{at}/calls"
    FileUtils.touch([calls, "#{calls}.env", "#{calls}.sign"])
    release = ->(body) { { tag_name: "v0.1.2", draft: false, html_url: "u", body: body.gsub("BASE", base).gsub("HEAD", @head) } }
    File.write("#{calls}.latest", JSON.dump(release["Promoted at `#{base}`"]))
    File.write("#{calls}.beta_feed", JSON.dump(assets: @beta_feed.map { |name| { name: name } }))
    File.write("#{calls}.releases", JSON.dump([release[newest]]))
    File.write("#{calls}.view", JSON.dump(tagName: "v0.1.2", url: "u"))
    # The last green run of release.yml was of the base, or of a commit that isn't there.
    File.write("#{calls}.green", JSON.dump(workflow_runs: @green == :none ? [] : [{ head_sha: @green == :gone ? "0" * 40 : base }]))
    File.write("#{calls}.pulls", JSON.dump(labelled ? [{ number: 5, title: "It", mergeCommit: { oid: @head } }] : []))
    own = event == "pull_request" ? [{ number: 5, sha: @head, draft: false, from: "o/r", base: @base }.merge(@own || {})] : []
    File.write("#{calls}.open", JSON.dump((own + @others).sort_by { |one| one[:number] }.map { |one| { number: one[:number], draft: one[:draft] || false, labels: Array(one[:labels]).map { |name| { name: name } }, base: { ref: one[:base] || "main" }, head: { sha: one[:sha], repo: { full_name: one[:from] || "o/r" } } } }))
    File.write("#{calls}.files", JSON.dump((@changes.empty? ? files : @changes).map { |one| { filename: one } }))
    File.write("#{calls}.none", JSON.dump(check_runs: []))
    File.write("#{calls}.noflows", JSON.dump(workflow_runs: []))
    # The runs of ci.yml that wait, beside this one, 9.
    File.write("#{calls}.waits", JSON.dump(workflow_runs: [{ id: 9, event: "pull_request", head_branch: "x", head_repository: { full_name: "o/r" } }] + @waits))
    # A result is STATUS CONCLUSION [BEGAN ENDED]. `rerun: WHEN` is a re-run of its run that waited and was cancelled then, as its newest run of ci.yml.
    (own + @others).each do |one|
      runs = Array(one[:result]).each_with_index.map { |(status, conclusion, began, ended), i| { id: 10 + i, status: status, conclusion: conclusion, started_at: began || "2026-01-01T00:00:00Z", completed_at: ended || "2026-01-01T00:10:00Z", app: { slug: "github-actions" } } }
      File.write("#{calls}.runs-#{one[:sha]}", JSON.dump(check_runs: runs)) unless runs.empty?
      flows = [{ id: 30, path: ".github/workflows/ios.yml", run_attempt: 3, conclusion: "cancelled", updated_at: "2026-01-02T00:00:00Z" }]
      flows << { id: 20, path: ".github/workflows/ci.yml", run_attempt: one[:rerun] ? 2 : 1, conclusion: one[:rerun] ? "cancelled" : "failure", updated_at: one[:rerun] || "2026-01-01T00:10:00Z" }
      File.write("#{calls}.flows-#{one[:sha]}", JSON.dump(workflow_runs: flows))
    end
    @github = { "github.event_name" => event, "github.ref" => ref, "github.token" => "a-token", "github.repository" => "o/r", "github.workspace" => @repo, "runner.temp" => @temp,
                "inputs.force" => @force, "github.base_ref" => event == "pull_request" ? @base : "", "inputs.bundle" => @bundle, "github.server_url" => "https://github.com", "github.run_id" => "9",
                "github.event.pull_request.number" => event == "pull_request" ? "5" : "", "github.event.pull_request.head.sha" => event == "pull_request" ? @head : "", "github.ref_name" => "main", "github.event.pull_request.head.repo.full_name" => from }
    @outer = { "PATH" => "#{at}/bin:/usr/bin:/bin:/usr/sbin:/sbin:#{File.dirname(`which jq`.strip)}", "HOME" => "#{at}/home", "CALLS" => calls, "FAIL" => fails, "RUNNER_TEMP" => @temp,
               "GITHUB_WORKSPACE" => @repo, "GITHUB_REPOSITORY" => "o/r", "GITHUB_SHA" => @head, "GITHUB_RUN_ID" => "9", "GITHUB_EVENT_NAME" => event, "GITHUB_STEP_SUMMARY" => "#{at}/summary" }
    @log, @jobs, @ended = +"", [], {}
    flow["jobs"].each { |name, job| run_job(name, job) }
    @calls = File.readlines(calls, chomp: true).reject { |one| one.start_with?("gh ", "df ") }.map(&:strip)
    @notes = File.readlines(calls, chomp: true)
    @envs = File.readlines("#{calls}.env", chomp: true).map { |one| one.split("|", -1) }
    @signs = File.read("#{calls}.sign").strip
    @summary = File.exist?("#{at}/summary") ? File.read("#{at}/summary") : ""
    @left = Dir.children(@temp)
    @builds = [LEFT, "blood/build", "build/other/old"].select { |one| File.exist?("#{@repo}/#{one}") }
    # What ci.yml's check left checked out: the last tree it merged, and on what.
    @main, @parents, @tree = git("rev-parse", "main"), git("rev-parse", "HEAD^@").split, git("ls-files").split("\n") if flow == CI
  end
  def fill(hash, known)
    (hash || {}).to_h { |key, text| [key, text.to_s.gsub(/\$\{\{(.*?)\}\}/) { value($1, known) }] }
  end


  def run_job(name, job)
    needs = Array(job["needs"])
    # A job with always() runs after needs that failed or were left out, as on GitHub.
    return unless job["if"].to_s.include?("always()") || needs.all? { |one| @ended.key?(one) && @ended[one] }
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

  # The head of PR N: 5 is the one whose run it is.
  def pr(number)
    number == 5 ? @head : @others.find { |one| one[:number] == number }[:sha]
  end

  def has?(file)
    @tree.include?(file)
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
  # ci.yml's "bundle" and "report" check out nothing, so they clear nothing either.
  cleared = w.jobs - %w[bundle report]
  stays = (cleared.empty? ? [LEFT] : []) + (cleared != ["dry-run"] && !cleared.empty? && !kept ? [] : ["blood/build"]) + ["build/other/old"]
  ok("  of what was there before stays: #{stays.join(", ")}", w.builds == stays, w.builds)
  yield w if block_given?
end

# A push to main.
case_of("a change of the app gives a beta", BETA) do |w|
  one = w.envs.find { |one| one[0] == "signed" }
  ok("  before the upload the engine's rule is looked at with the certificate and team of project.yml, in the folder of the run",
     w.calls[-2] == "signed #{SHA1} #{TEAM}" && w.notes.include?("certificate find #{NAME} #{TEAM}") && w.signs.match?(%r{\ABLOOD=.*/clawban-blood-toolchains/blood-[0-9a-f]{16}/bin/blood\b}), w.calls, w.signs)
  ok("  the check is the one for a release", w.calls[1] == "check --release", w.calls)
  ok("  it sees no token, and its log says neither the certificate nor the team", one && one[5] == "" && one[6] == "0" && w.log.include?("signed for team (the team), by (the certificate)") && !w.log.include?(TEAM), one, w.log)
  ok("  what an earlier run packed is gone before", !w.log.include?("old build"), w.log)
end
case_of("only the label: no beta, and a release", %w[toolchain check promote], files: ["README.md"], labelled: true)
case_of("a change of the app, in a PR with the label: a beta and a release", BETA + %w[promote], labelled: true)
{ "toolchain" => 1, "check" => 2, "certificate" => 4, "signed" => 5, "publish" => 6 }.each do |one, runs|
  case_of("#{one} fails: nothing after it, no upload and no release", BETA[0, runs], labelled: true, fails: one, good: false)
end

# A red check on main names what was merged since the last green run, and the run stays red.
{ base: "since the last green run, of", gone: "at least, as the last green run can't be told", none: "at least, as the last green run can't be told" }.each do |green, says|
  case_of("the check is red, and the last green run #{green == :base ? "was of the commit before" : green == :gone ? "is of a commit that isn't there" : "can't be found"}: it is named", BETA[0, 2],
          jobs: ["check"], fails: "check", good: false, green: green) do |w|
    named = w.log.lines.grep(/\A::error title=The check on main is red::Merged /)
    ok("  as an error that names the change", named.size == 1 && named[0].include?(says) && named[0].include?(" Change"), w.log)
    ok("  and in the run's summary", w.summary.include?("### The check on main is red") && w.summary.include?("- ") && w.summary.include?(" Change"), w.summary)
  end
end
case_of("a green check names nothing", BETA) { |w| ok("  no such error", !w.log.include?("The check on main is red"), w.log) }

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
case_of("nothing changed, but beta-feed is missing appcast.xml: a beta runs to restore it", BETA, files: ["README.md"], newest: "Built from `HEAD`", beta_feed: ["beta.json"])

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

# A pull request, and ci.yml by hand. "bundle" says which PRs, "check" checks them, "report" gives each head its result as the check main requires.
CHECKS = %w[toolchain check]
NEEDS_CI = File.read("#{ROOT}/scripts/ci-bundle.sh")[/space\.sh (\d+)/, 1].to_i * 1_048_576
ALL_CI = %w[bundle check report]
def pull(what, wants, files: ["blood/mac/main.blood"], room: [NEEDS_CI], **how, &more)
  case_of("pull request: #{what}", wants, flow: CI, event: "pull_request", ref: "refs/pull/5/merge", from: "o/r", files: files, room: room, **how, &more)
end
# What gh was asked to do: "made SHA" for a check in progress, "gave ID CONCLUSION" for a result, "started main's check".
def told(w)
  w.notes.grep(/^gh api -X (POST|PATCH)|^gh workflow run/).map do |one|
    case one
    when /^gh api -X POST .*-f name=build-and-test -f head_sha=(\h{40}) -f status=in_progress/ then "made #{$1}"
    when %r{^gh api -X PATCH repos/o/r/check-runs/(\d+) -f status=completed -f conclusion=(\w+)} then "gave #{$1} #{$2}"
    when "gh workflow run ci.yml --repo o/r --ref main -f bundle=true" then "started main's check"
    else one
    end
  end
end
pull("one PR alone: it is checked against main, and its head gets the result", CHECKS, jobs: ALL_CI) do |w|
  ok("  a check in progress, then its result", told(w) == ["made #{w.pr(5)}", "gave 71 success"], told(w))
  ok("  check.sh gets main as the base, on the PR merged into main", w.calls.last == "check --base #{w.main}" && w.parents == [w.main, w.pr(5)], w.calls, w.parents)
  ok("  only gh sees a token, and it works in the run's own folder", w.envs.all? { |one| one[0] == "gh" ? one[1] == w.temp : one[5] == "" && one[6] == "0" }, w.envs)
  ok("  room is looked for before Blood is fetched", room_of(w) == ROOM, w.notes)
end
pull("its check fails: its head gets a failure, and the job that checked doesn't fail for it", CHECKS, fails: "check", jobs: ALL_CI) { |w| ok("  the result", told(w).last == "gave 71 failure", told(w)) }
[["docs/a.md", "README.md"], ["project.yml"]].each do |files|
  pull("only #{files.join(" and ")} changed: nothing is checked, and it passes", [], jobs: ALL_CI, files: files) do |w|
    ok("  and nobody looks at the disk", w.notes.grep(LOOKS).empty? && told(w).last == "gave 71 success", w.notes)
  end
end
%w[.github/workflows/ios.yml scripts/ci-ios-plan.sh scripts/ci-release-plan.sh scripts/ci-promote-plan.sh].each { |one| pull("#{one} changed, which the tests read: it runs", CHECKS, files: [one]) }
pull("only what looks like blood/ changed: nothing is checked either", [], files: %w[docs/blood/a.md bloody/a.blood], jobs: ALL_CI)
{ "docs/old.blood" => "moved out of blood/", nil => "deleted in blood/" }.each { |to, what| pull("a file is #{what}: it runs", CHECKS, files: [], moved: { "blood/mac/old.blood" => to }) }
pull("too little room: nothing is fetched or checked, the job fails, and the head gets no result", [], room: [NEEDS_CI - 1], good: false, jobs: ALL_CI) do |w|
  ok("  it says for what, and the check in progress is marked cancelled", w.log.include?("and this check needs #{NEEDS_CI / 1_048_576} GB") && told(w).last == "gave 71 cancelled", w.log, told(w))
end
pull("Blood can't be fetched: its check doesn't run, and the head gets no result", CHECKS[0, 1], fails: "toolchain", good: false) { |w| ok("  cancelled", told(w).last == "gave 71 cancelled", told(w)) }
pull("what it built can't be removed: Blood's own folder goes all the same, the job fails, and the result stands", CHECKS, fails: "tracked", good: false, kept: true) { |w| ok("  passed", told(w).last == "gave 71 success", told(w)) }
pull("one from a fork runs nothing", [], jobs: [], from: "somebody/r")
case_of("ci.yml by hand: all of check.sh on what it is run on, and no result is given", CHECKS, flow: CI, event: "workflow_dispatch", room: [NEEDS_CI], jobs: %w[bundle check]) do |w|
  ok("  it gets --all, and gh is asked nothing", w.calls.last == "check --all" && w.notes.grep(/^gh /).empty?, w.calls, w.notes)
end

# In bulk. Beside the PR whose run it is, #5, others wait: a draft, one from a fork, one with a result, and those whose newest check is none.
WAIT = [{ number: 3, draft: true }, { number: 4, result: [%w[completed success]] }, { number: 6 }, { number: 7, from: "somebody/r" },
        { number: 8, result: [%w[completed failure], %w[completed cancelled]] }, { number: 9, result: [%w[in_progress]] }, { number: 2, result: [%w[completed failure]] }]
pull("four that wait: one check takes them all, by number, and each head gets its result", CHECKS, jobs: ALL_CI, others: WAIT) do |w|
  made = told(w).grep(/^made/).map { |one| one.split.last }
  ok("  #5, #6, #8 and #9: not the draft, the one from a fork, nor those that passed or failed", made == [5, 6, 8, 9].map { |n| w.pr(n) }, told(w))
  ok("  all of them in one check", w.calls.count { |one| one.start_with?("check ") } == 1 && %w[6 8 9].all? { |n| w.has?("blood/others/#{n}") }, w.calls)
  ok("  each gets its own result", told(w).grep(/^gave/) == ["gave 71 success", "gave 72 success", "gave 73 success", "gave 74 success"], told(w))
end
pull("one of them fails: only the first half is checked again, down to the oldest, and the rest is for the next check", %w[toolchain check check check], jobs: ALL_CI, others: [{ number: 6 }, { number: 8 }], fails: "check-6") do |w|
  ok("  #5 passes, #6 and #8 are cancelled for the next check, which starts", told(w).grep(/^gave|^started/) == ["gave 71 success", "gave 72 cancelled", "gave 73 cancelled", "started main's check"], told(w), w.calls)
  ok("  their text says so", w.notes.grep(%r{check-runs/7[23] }).all? { |one| one.include?("Checked next") && one.include?("The next check, which starts now, takes it.") }, w.notes.grep(/check-runs/))
end
pull("six wait: the four oldest are checked, and the next check takes the others", CHECKS, jobs: ALL_CI, others: [1, 2, 3, 4, 6].map { |n| { number: n } }) do |w|
  ok("  #1 to #4, in one check", told(w).grep(/^made/) == [1, 2, 3, 4].map { |n| "made #{w.pr(n)}" } && w.calls.count { |one| one.start_with?("check ") } == 1, told(w))
  ok("  and the next check starts, for #5 and #6", told(w).last == "started main's check" && w.log.include?("For the next check: #5 #6"), told(w), w.log)
end
pull("one labelled ci-first is checked alone and first, and the next check takes the others", CHECKS, jobs: ALL_CI, others: [{ number: 6 }, { number: 8, labels: %w[bug ci-first] }, { number: 9, labels: ["ci-first"] }]) do |w|
  ok("  #8, the oldest of the two", told(w) == ["made #{w.pr(8)}", "gave 71 success", "started main's check"], told(w))
end
pull("  its own PR labelled so is too", CHECKS, jobs: ALL_CI, own: { labels: ["ci-first"] }, others: [{ number: 6 }]) { |w| ok("  #5 alone", told(w) == ["made #{w.pr(5)}", "gave 71 success", "started main's check"], told(w)) }
pull("its own PR is checked again though it has a result, as when it is run again", CHECKS, jobs: ALL_CI, own: { result: [%w[completed failure]] }) { |w| ok("  it", told(w) == ["made #{w.pr(5)}", "gave 71 success"], told(w)) }
pull("a draft's own run checks it, and takes the others", CHECKS, jobs: ALL_CI, own: { draft: true }, others: [{ number: 6 }]) { |w| ok("  both", told(w).grep(/^gave/).size == 2, told(w)) }
pull("a PR to another branch: the PRs to each branch are a bundle, checked one after the other", %w[toolchain check check], jobs: ALL_CI, base: "feat/x", others: [{ number: 6 }, { number: 8, base: "feat/x" }]) do |w|
  ok("  all three, each with its result", told(w) == ["made #{w.pr(5)}", "made #{w.pr(6)}", "made #{w.pr(8)}", "gave 71 success", "gave 72 success", "gave 73 success"], told(w))
  ok("  #5 and #8 together on feat/x, then #6 on main", w.log.scan(/^== (.*) on (\S+) at/) == [["#5 and #8", "feat/x"], ["#6", "main"]], w.log)
end
pull("a PR that changes ci.yml is checked alone, and then main's check takes those that waited", CHECKS, jobs: ALL_CI, others: [{ number: 6 }], changes: [".github/workflows/ci.yml", "blood/mac/main.blood"]) do |w|
  ok("  only it, and main's check starts after", told(w) == ["made #{w.pr(5)}", "gave 71 success", "started main's check"], told(w))
end
pull("  with nobody waiting, nothing is started", CHECKS, jobs: ALL_CI, others: [{ number: 6, result: [%w[completed success]] }], changes: [".github/workflows/ci.yml"]) { |w| ok("  nothing", told(w).last == "gave 71 success", told(w)) }
# A re-run asked for while another check ran waits, and a newer run takes its place: GitHub cancels it and gives the head its earlier result back,
# as a copy that begins when the re-run ended. The next check takes it all the same, and once a check that ran since has a result, it is done.
AGAIN_AT = "2026-01-01T01:00:00Z"
pull("a re-run that waited and was replaced: the next check takes its PR", CHECKS, jobs: ALL_CI, others: [{ number: 6, result: [["completed", "failure", AGAIN_AT, AGAIN_AT]], rerun: AGAIN_AT }]) do |w|
  ok("  #5 and #6", told(w).grep(/^made/) == ["made #{w.pr(5)}", "made #{w.pr(6)}"], told(w))
end
pull("  once a check that ran after it has a result, it is done", CHECKS, jobs: ALL_CI, others: [{ number: 6, result: [["completed", "failure", "2026-01-01T01:02:00Z", "2026-01-01T01:20:00Z"]], rerun: AGAIN_AT }]) do |w|
  ok("  #5 alone", told(w).grep(/^made/) == ["made #{w.pr(5)}"], told(w))
end
pull("  a re-run that wasn't replaced is the PR's own run", CHECKS, jobs: ALL_CI, others: [{ number: 6, result: [%w[completed failure]] }]) { |w| ok("  #5 alone", told(w).grep(/^made/) == ["made #{w.pr(5)}"], told(w)) }
# One conflict costs the others no second round: those that merge have their result in this run, and the one that conflicts goes to the next check.
pull("one that conflicts only with a PR before it: the others have their result at once, and the next check takes it", CHECKS, jobs: ALL_CI,
     others: [{ number: 6, writes: { "blood/mac/main.blood" => "other\n" } }, { number: 8 }]) do |w|
  ok("  #5 and #8 pass, #6 is for the next check, which starts", told(w) == ["made #{w.pr(5)}", "made #{w.pr(6)}", "made #{w.pr(8)}", "gave 71 success", "gave 72 cancelled", "gave 73 success", "started main's check"], told(w))
  ok("  one check, without #6", w.calls.count { |one| one.start_with?("check ") } == 1 && w.has?("blood/others/8") && !w.has?("blood/others/6"), w.calls)
  ok("  its text says why", w.log.include?("For the next check: #6.") && w.notes.grep(/check-runs\/72 /).first.to_s.include?("Checked next"), w.log)
end
# A run that ends, also one that was cancelled, starts the next check only when none waits that takes the PRs: else it would take the place of that one.
CONFLICTS = [{ number: 6, writes: { "blood/mac/main.blood" => "other\n" } }, { number: 8 }]
{ "a PR's own run" => [{ id: 12, event: "pull_request", head_branch: "pr12", head_repository: { full_name: "o/r" } }, false],
  "a check of the PRs on main" => [{ id: 13, event: "workflow_dispatch", head_branch: "main", display_title: "Check of the PRs that wait", head_repository: { full_name: "o/r" } }, false],
  "only a check by hand of all of main, which takes no PR" => [{ id: 15, event: "workflow_dispatch", head_branch: "main", display_title: "CI", head_repository: { full_name: "o/r" } }, true],
  "only a fork's run, which takes no PR" => [{ id: 14, event: "pull_request", head_branch: "x", head_repository: { full_name: "somebody/r" } }, true] }.each do |what, (run, starts)|
  pull("one is left for the next check, and #{what} waits: #{starts ? "the next check starts" : "none is started"}", CHECKS, jobs: ALL_CI, others: CONFLICTS, waits: [run]) do |w|
    ok("  #{starts ? "started" : "not started, and it says why"}", (told(w).last == "started main's check") == starts && (starts || w.log.include?("A check of PRs already waits")), told(w))
  end
end
case_of("ci.yml by hand with `bundle`: the PRs to main that wait, and no other", CHECKS, flow: CI, event: "workflow_dispatch", bundle: "true", room: [NEEDS_CI], jobs: ALL_CI, others: [{ number: 6 }, { number: 3, draft: true }]) do |w|
  ok("  #6", told(w) == ["made #{w.pr(6)}", "gave 71 success"], told(w))
end
case_of("  with none waiting, nothing is checked", [], flow: CI, event: "workflow_dispatch", bundle: "true", jobs: ["bundle"], others: [{ number: 6, result: [%w[completed success]] }])

at_once do
  jobs = CI["jobs"]
  ok("ci.yml has three jobs, and none has the name of the check main requires: only the report gives it", jobs.keys == ALL_CI && jobs.values.none? { |job| job.key?("name") } &&
     jobs["bundle"]["steps"][0]["run"].include?("-f name=build-and-test"), jobs.keys)
  # But slow.yml's, which starts when a release run has ended.
  ok("  no label starts it or any other", Dir["#{ROOT}/.github/workflows/*.yml"].none? { |one| File.read(one)[/^on:.*?^\S/m].sub("    types: [completed]\n", "").include?("types") } &&
     SLOW[true]["workflow_run"]["types"] == ["completed"])
  jobs.each do |name, job|
    sum = job["steps"].sum { |one| one["timeout-minutes"].to_i }
    ok("  #{name}: each step has a limit, and the job's is at least 10 minutes more than their sum", job["steps"].all? { |one| one["uses"] || one["timeout-minutes"] } && job["timeout-minutes"] >= sum + 10, "sum #{sum}, job #{job["timeout-minutes"]}")
  end
  ok("  the check has all of the history in its checkout, for the merges", jobs["check"]["steps"][0]["with"]["fetch-depth"] == 0, jobs["check"]["steps"][0])
  ok("  and one that the report started is of main as it is when it begins, any other of what started it",
     jobs["check"]["steps"][0]["with"]["ref"] == "${{ inputs.bundle && 'main' || '' }}" && jobs["report"]["steps"][0]["run"].include?("gh workflow run ci.yml --repo \"$GITHUB_REPOSITORY\" --ref main -f bundle=true"), jobs["check"]["steps"][0])
  ok("  the job that runs the PRs' code can only read", CI["permissions"] == { "contents" => "read" } && !jobs["check"].key?("permissions"), CI["permissions"])
  ok("  the two that write may write checks and nothing else, the bundle may read runs, and the report may start main's check", jobs["bundle"]["permissions"] == { "checks" => "write", "pull-requests" => "read", "actions" => "read" } &&
     jobs["report"]["permissions"] == { "checks" => "write", "actions" => "write" }, jobs["bundle"]["permissions"], jobs["report"]["permissions"])
  small = jobs.values_at("bundle", "report").flat_map { |job| job["steps"] }
  ok("  they check out nothing, run nothing of the repo, and begin in the run's own folder", small.none? { |one| one["uses"] } &&
     small.all? { |one| one["run"].start_with?("cd \"$RUNNER_TEMP\"\n") && !one["run"].match?(%r{(?<![\w/])(scripts|blood)/}) }, small.map { |one| one["run"][0, 60] })
  ok("  the check is the first program of its step, by `exec`, and the script tells check.sh", jobs["check"]["steps"].map { |one| one["run"].to_s }.join.scan(%r{(\S+) scripts/ci-bundle\.sh}) == [["exec"]] * 2 &&
     File.read("#{ROOT}/scripts/ci-bundle.sh").include?('kill -TERM "$child"'))
  # The line: GitHub runs one job of a group, and keeps only the newest that waits. The group and whether it is cut off, by what starts a run.
  line = ->(event, base, from, bundle, ref) do
    known = { "github.event_name" => event, "github.base_ref" => base, "github.event.pull_request.head.repo.full_name" => from, "github.repository" => "o/r", "inputs.bundle" => bundle, "github.ref" => ref }
    CI["concurrency"].values_at("group", "cancel-in-progress").map do |text|
      code = text[/\$\{\{(.*)\}\}/m, 1].gsub(/format\('ci-\{0\}', github\.ref\)/, "(\"ci-\" + #{ref.dump})")
      code = code.gsub(/'([^']*)'|\b(?:github|inputs)(?:\.[\w-]+)+/) { $1 ? $1.dump : known.fetch($&).then { |is| is == "" ? "nil" : is.dump } }
      eval(code.gsub('"true"', "true")) # rubocop:disable Security/Eval
    end
  end
  { ["pull_request", "main", "o/r", "", "refs/pull/5/merge"] => ["ci-bundle", false], ["pull_request", "feat/x", "o/r", "", "refs/pull/5/merge"] => ["ci-bundle", false],
    ["pull_request", "main", "somebody/r", "", "refs/pull/5/merge"] => ["ci-refs/pull/5/merge", true], ["workflow_dispatch", "", "", "true", "refs/heads/main"] => ["ci-bundle", false],
    ["workflow_dispatch", "", "", "", "refs/heads/x"] => ["ci-refs/heads/x", true] }.each do |given, wants|
    ok("  #{given[0]} #{given[1]} #{given[2]} #{given[3]}: in the line #{wants[0]}, #{wants[1] ? "cut off by a newer one" : "never cut off"}", line[*given] == wants, line[*given])
  end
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
    ok("  Blood and its packages are in the stable toolchain folder", w.signs.match?(%r{\A.*/clawban-blood-kept/bloods/blood-[0-9a-f]{16}/home/\.cache/blood/v1/pkgs wait=#{jobs == ["testflight"] ? 1 : ""}\z}), w.signs)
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
iphone("by hand on main with `force`: an upload at any time", ARCHIVE + %w[upload], sent: "HEAD", force: "true", **by_hand)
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
  jobs = [FLOW, CI, IOS, SAN, SLOW].flat_map { |flow| flow["jobs"].to_a }
  # But for the small ones of ci.yml, sanitizers.yml and slow.yml, which check out nothing.
  jobs = jobs.reject { |name, job| %w[bundle report whether gave-way].include?(name) && job["steps"].none? { |one| one["uses"] } }
  ok("every job checks out by itself and leaves there what git doesn't know", jobs.size == 8 && jobs.all? { |_, job| job["steps"].map { |one| one.dig("with", "clean") if one["uses"].to_s.start_with?("actions/checkout") } == [false] + [nil] * (job["steps"].size - 1) }, jobs.map(&:first))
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
  runs = Dir[*%w[blood/pack/* scripts/ci-*-plan.sh blood/scripts/pack/**/* .github/workflows/release.yml].map { |one| "#{ROOT}/#{one}" }] - [File.expand_path(__FILE__)]
  python = runs.select { |one| File.file?(one) && File.binread(one).match?(/python|\.py\b/in) }
  ok("nothing that it runs needs Python, but for blood/scripts/check.sh", runs.size > 10 && python.empty?, python)
  ok("only the release job may write", FLOW["jobs"].select { |_, job| job["permissions"].to_h.value?("write") }.keys == ["release"])
  lines = FLOW["jobs"].transform_values { |job| job["concurrency"].to_h.values_at("group", "cancel-in-progress") }
  ok("of several pushes only the newest is checked, and a release or a dry run that has begun is never cancelled",
     !FLOW.key?("concurrency") && lines["check"] == ["rune-release-check-${{ github.ref }}", true] && lines["release"] == ["clawban-release", false] &&
     lines["dry-run"][1] == false && lines.values.map(&:first).uniq.size == 3, lines)
end
[["push", "refs/heads/other"], ["pull_request", "refs/heads/main"], ["schedule", "refs/heads/main"]].each { |event, ref| case_of("#{event} on #{ref} would run no job", [], jobs: [], event: event, ref: ref) }

# What holds for every workflow there is. The repo is public, and all of them run on a Mac of our own.
ALL = Dir["#{ROOT}/.github/workflows/*"].to_h { |one| [File.basename(one), File.read(one).then { |text| [text, YAML.load(text)] }] }
at_once { ok("there are the workflows we know, and no other", ALL.keys.sort == %w[ci.yml ios.yml release.yml sanitizers.yml slow.yml], ALL.keys) }
ALL.each do |file, (text, flow)|
  on = flow[true] || flow["on"]
  jobs = flow["jobs"].values
  at_once do
    # Others, as pull_request_target or workflow_run, would give what comes from a fork a token of ours.
    # The daily sanitizers and the slow steps alone start by the clock as well, and the slow steps when a release run of a push to main passed.
    more = { "sanitizers.yml" => %w[schedule], "slow.yml" => %w[schedule workflow_run] }.fetch(file, [])
    ok("#{file} starts by a push to main, by a pull request or by hand, and by nothing else#{" but #{more.join(" and ")}" unless more.empty?}", (on.keys - %w[push pull_request workflow_dispatch] - more).empty? && [nil, ["main"]].include?(on.dig("push", "branches")) && (on["push"].nil? || on["push"].keys == ["branches"]), on)
    ok("  each job runs on the build Mac, and none is a workflow from elsewhere", jobs.all? { |job| job["runs-on"] == %w[self-hosted clawban-build-mac] && !job.key?("uses") }, jobs.map { |job| job["runs-on"] })
    ok("  no switch outside the repo", !text.match?(/\bvars\b\s*[.\[]/), text.lines.grep(/vars/))
    publish = flow["jobs"].select { |_, job| job["steps"].any? { |step| step["run"].to_s.gsub(/^\s*#.*/, "").match?(/(?<![\w-])(publish|promote)\.sh(?! --dry-run )/) } }.keys
    ok("  #{file == "release.yml" ? "its release job alone publishes" : "it publishes nothing"}", publish == (file == "release.yml" ? ["release"] : []), publish)
  end
  next unless on.key?("pull_request")
  at_once do
    from = ->(repo) { { "github.event_name" => "pull_request", "github.ref" => "refs/pull/5/merge", "github.repository" => "o/r", "github.event.pull_request.head.repo.full_name" => repo } }
    runs = ->(repo) { flow["jobs"].select { |_, job| !job["if"] || value(job["if"], from[repo]) }.keys }
    ok("  a pull request from a fork runs none of its jobs, one from here does", runs["somebody/r"].empty? && !runs["o/r"].empty?, runs["somebody/r"], runs["o/r"])
  end
end
# Only the first program of a step is told that its job is cancelled. check.sh ends what it finds of its own then, and the runner's clean-up what is left.
EXEC = { "ci.yml" => 0, "release.yml" => 1 }.freeze
EXEC.each { |file, many| at_once { ok("#{file}: check.sh is the first program of its step", ALL[file][0].scan(%r{(\S+) blood/scripts/check\.sh --}) == [["exec"]] * many) } }

# One whole check at a time on the build Mac, a release first, and the daily sanitizers give way to any other.
at_once do
  envs = ALL.to_h { |file, (_, flow)| [file, flow["jobs"].values.flat_map { |job| job["steps"] }.select { |step| step["run"].to_s.match?(%r{(blood/scripts/check|scripts/ci-bundle)\.sh}) }.map { |step| step["env"].to_h.slice(*%w[CLAWBAN_CHECK_PLACES CLAWBAN_CHECK_FIRST CLAWBAN_CHECK_GIVES_WAY CLAWBAN_PROOFS]) }] }
  gives = [{ "CLAWBAN_CHECK_PLACES" => "1", "CLAWBAN_CHECK_GIVES_WAY" => "${{ steps.folder.outputs.folder }}/gave-way" }]
  way = ->(name) { { "CLAWBAN_CHECK_PLACES" => "1", "CLAWBAN_CHECK_GIVES_WAY" => "${{ steps.folder.outputs.folder }}/#{name}" } }
  ok("each check takes the one place, a release goes first, both of these leave and go by proofs, and the sanitizers, main's fill, its cones and the slow steps give way",
     envs["ci.yml"] == [{ "CLAWBAN_CHECK_PLACES" => "1", "CLAWBAN_PROOFS" => "1" }] && envs["release.yml"] == [{ "CLAWBAN_CHECK_PLACES" => "1", "CLAWBAN_CHECK_FIRST" => "1", "CLAWBAN_PROOFS" => "1" }] &&
     envs["ios.yml"] == [] && envs["sanitizers.yml"] == gives && envs["slow.yml"] == [way["keep-gave-way"], way["cones-gave-way"], *gives], envs)
end
# slow.yml's Gave way: a run that gave way, or only kept or listed and did so, has no result; keeping or listing that failed has one, also when the
# slow steps gave way. Keeping or listing that gave its place didn't fail. RUN KEPT CONES, and which gave way: the slow steps, keeping, the cones.
at_once do
  step = ALL["slow.yml"][1]["jobs"]["check"]["steps"].find { |one| one["id"] == "gave-way" }
  cases = { %w[yes success skipped slow] => "yes", %w[yes failure skipped slow] => "", %w[yes skipped skipped slow] => "yes", %w[no success success] => "yes", %w[no failure skipped] => "",
            %w[yes failure skipped] => "", %w[yes failure skipped keep] => "yes", %w[no failure skipped keep] => "yes", %w[no success failure cones] => "yes", %w[no success failure] => "",
            %w[no skipped success] => "yes", %w[yes success failure slow] => "" }
  got = cases.keys.to_h do |run, kept, cones, gave|
    Dir.mktmpdir("gave") do |at|
      File.write({ "slow" => "#{at}/gave-way", "keep" => "#{at}/keep-gave-way", "cones" => "#{at}/cones-gave-way" }[gave], "gave way to process 1\n") if gave
      File.write("#{at}/out", "")
      _, done = Open3.capture2e({ "FOLDER" => at, "RUN" => run, "KEPT" => kept, "CONES" => cones, "GITHUB_OUTPUT" => "#{at}/out", "PATH" => "/usr/bin:/bin" }, "/bin/bash", "-e", "-c", step["run"], unsetenv_others: true)
      [[run, kept, cones, gave].compact, done.success? ? File.read("#{at}/out")[/gave-way=(\w+)/, 1].to_s : "fails"]
    end
  end
  ok("slow.yml: keeping or listing that failed stays red, also when the slow steps after it gave way, and one that gave its place is cancelled", got == cases, got)
end
# What builds, signs and publishes goes by no proof: whether it runs hangs on the plan alone, and no step of it reads or names one.
at_once do
  release = FLOW["jobs"]["release"]
  steps = release["steps"].select { |one| ["Whom the engine listens to", "Publish beta", "Release to everyone"].include?(one["name"]) }
  ok("the job that publishes is left out by no proof, only by the plan, and follows a check that passed", release["needs"] == "check" && !release["if"].match?(/always|failure|cancelled/) && !release.to_s.match?(/proof/i) &&
     steps.map { |one| one["if"] } == ["needs.check.outputs.plan == 'release'"] * 2 + ["needs.check.outputs.promote == 'promote'"], steps.map { |one| one["if"] })
  scripts = Dir[*%w[blood/pack/* blood/scripts/pack/signed.sh scripts/ci-*-plan.sh].map { |one| "#{ROOT}/#{one}" }].select { |one| File.binread(one).match?(/CLAWBAN_PROOFS|proofs\.py/n) }
  ok("  nor does any script that it runs, or a plan, know of proofs", scripts.empty?, scripts)
end
# The daily sanitizers and the slow steps after a release are built alike: they run when nothing else does, and give way to any other check.
{ "sanitizers.yml" => [SAN, "sanitizers", "The sanitizers on main are red"], "slow.yml" => [SLOW, "slow", "The slow steps on main are red"] }.each do |file, (flow, id, title)|
at_once do
  on, jobs = flow[true], flow["jobs"]
  if file == "sanitizers.yml"
    ok("sanitizers.yml: by the clock and by hand, on main alone", on.keys == %w[schedule workflow_dispatch] && on["workflow_dispatch"].nil? && jobs["whether"]["if"] == "github.ref == 'refs/heads/main'" && jobs["check"]["needs"] == "whether", on)
  else
    ok("slow.yml: after a release run of a push to main that passed, by the clock and by hand, on main alone, one at a time and none cut off",
       on.keys == %w[workflow_run schedule workflow_dispatch] && on["workflow_run"] == { "workflows" => ["Release"], "types" => ["completed"], "branches" => ["main"] } && on["workflow_dispatch"].nil? &&
       jobs["whether"]["if"] == "github.ref == 'refs/heads/main' && (github.event_name != 'workflow_run' || (github.event.workflow_run.conclusion == 'success' && github.event.workflow_run.event == 'push'))" &&
       jobs["check"]["needs"] == "whether" && flow["concurrency"] == { "group" => "slow-steps", "cancel-in-progress" => false }, on, jobs["whether"]["if"])
    ok("  of main as it is when it starts, with nothing but the default checkout", jobs["check"]["steps"][0] == { "uses" => "actions/checkout@v4", "with" => { "clean" => false } }, jobs["check"]["steps"][0])
  end
  ok("  only its job that cancels may write, to the runs alone, and the check can only read", flow["permissions"] == { "contents" => "read" } && jobs["whether"]["permissions"] == { "actions" => "read" } &&
     jobs["check"]["permissions"] == { "actions" => "read", "contents" => "read" } && jobs["gave-way"]["permissions"] == { "actions" => "write" }, jobs.transform_values { |job| job["permissions"] })
  small = jobs.values_at("whether", "gave-way").flat_map { |job| job["steps"] }
  ok("  its two small jobs check out nothing and begin in the run's temporary folder", small.none? { |one| one["uses"] } && small.all? { |one| one["run"].start_with?("cd \"$RUNNER_TEMP\"\n") }, small)
  # After a release, main's database is kept first, in a step of its own that gives way to no one, and the slow steps come after it.
  steps = jobs["check"]["steps"]
  # The watch is ci-gives-way.sh --any, with a token: it gives way to any other run, also one that only runs, and looks at once.
  mine = steps.find { |one| one["id"] == id }
  ok("  the #{id} steps, as the first program of their step, and the watch beside them, which gives way to any run, neither reads nor writes the step's output",
     mine["run"].to_s.lines.map(&:strip).reject(&:empty?) == ['scripts/ci-gives-way.sh --any $$ "$CLAWBAN_CHECK_GIVES_WAY" </dev/null >/dev/null 2>&1 &', "exec scripts/ci-bundle.sh --#{id}"] &&
     mine["env"]["GH_TOKEN"] == "${{ github.token }}", steps)
  if file == "slow.yml"
    keep, cones, gave = %w[keep cones gave].map { |name| steps.find { |one| one["id"] == name } }
    at = ->(one) { steps.index(one) }
    ok("  the cones watch for a run that waits for a runner, with a token, beside their first program, and end when one does",
       cones && cones["run"].lines.map(&:strip).last(2) == ['scripts/ci-gives-way.sh $$ "$CLAWBAN_CHECK_GIVES_WAY" </dev/null >/dev/null 2>&1 &', "exec scripts/ci-bundle.sh --cones"] &&
       cones["env"]["GH_TOKEN"] == "${{ github.token }}", cones)
    # All of it: one that is overdue has its turn, which ends after 50 minutes, before the step's own limit, and each other gives way as the cones do.
    ok("  and so does keeping, but for a fill that is overdue: that gives way to no one, for 50 minutes at most",
       keep && keep["env"]["GH_TOKEN"] == "${{ github.token }}" && keep["timeout-minutes"] > 50 && keep["run"].lines.map(&:strip) == [
         'file="$CLAWBAN_CHECK_GIVES_WAY"',
         'if [ "$HOW" = --keep ] && why="$(scripts/ci-turn.sh)"; then',
         'echo "Keeping has its turn, and gives way to nobody for 50 minutes: $why"',
         "unset CLAWBAN_CHECK_GIVES_WAY",
         'scripts/ci-gives-way.sh --after 3000 $$ "$file" </dev/null >/dev/null 2>&1 &',
         "else",
         'scripts/ci-gives-way.sh $$ "$file" </dev/null >/dev/null 2>&1 &',
         "fi",
         'exec scripts/ci-bundle.sh "$HOW"'], keep)
    ok("  main's database is kept first, or a PR's check of this tree taken, in a step that gives way to any check, then the cones alone, and the slow steps begin from nothing after them, only when neither gave way",
       keep && keep["run"].lines.last.strip == 'exec scripts/ci-bundle.sh "$HOW"' && keep["if"] == "needs.whether.outputs.keep != ''" && keep["env"]["HOW"] == "${{ needs.whether.outputs.keep == 'yes' && '--keep' || '--adopt' }}" &&
       cones && cones["run"].lines.last.strip == "exec scripts/ci-bundle.sh --cones" && cones["run"].include?('[ -s "$FOLDER/keep-gave-way" ]') && gave && gave["if"].start_with?("always()") &&
       at[keep] < at[cones] && at[cones] < at[gave] && at[gave] < at[steps.find { |one| one["name"] == "Clear what keeping built" }] && at[gave] < at[steps.find { |one| one["id"] == "slow" }] &&
       steps.find { |one| one["id"] == "slow" }["if"] == "!cancelled() && needs.whether.outputs.run == 'yes' && steps.folder.outputs.folder != '' && steps.gave.outputs.gave != 'yes'" &&
       jobs["check"]["if"] == "needs.whether.outputs.run == 'yes' || needs.whether.outputs.keep != '' || needs.whether.outputs.cones == 'yes'", steps)
  end
  jobs.each do |name, job|
    steps = job["steps"].select { |one| one["run"] }
    sum = steps.sum { |one| one["timeout-minutes"].to_i }
    ok("  #{name}: each step has a limit, and the job's is at least 10 minutes more than their sum", steps.all? { |one| one["timeout-minutes"] } && job["timeout-minutes"] >= sum + 10, "sum #{sum}, job #{job["timeout-minutes"]}")
  end
  ok("  a run that gave way is cancelled, and the next counts only one that passed or failed", jobs["gave-way"]["if"] == "always() && needs.check.outputs.gave-way == 'yes'" &&
     ALL[file][0].include?('select(.conclusion == "success" or .conclusion == "failure")'))
  red = jobs["check"]["steps"].find { |one| one["name"] == "What came since the last green run" }
  ok("  a real failure names what landed since the last green run, and one that gave way names nothing",
     red && red["if"] == "always() && #{file == "slow.yml" ? "(steps.keep.outcome == 'failure' || steps.cones.outcome == 'failure' || steps.slow.outcome == 'failure')" : "steps.#{id}.outcome == 'failure'"} && steps.gave-way.outputs.gave-way != 'yes'" && jobs["check"]["steps"].index(red) > jobs["check"]["steps"].index { |one| one["id"] == "gave-way" }, red)
  [[true, "since the last green run, of 1111111111", "2222222222 Change one; 3333333333 Change two"], [false, "at least, as the last green run can't be told", "4444444444"]].each do |found, says, names|
    Dir.mktmpdir("red") do |at|
      stand_in("#{at}/bin/gh", "gh", <<~SH)
        for ((i = 1; i <= $#; i++)); do [ "${!i}" != --jq ] || { i=$((i + 1)); jq="${!i}"; }; done
        case "$*" in *workflows/#{file}/runs*) printf '%s' '#{JSON.dump(workflow_runs: found ? [{ id: 2, head_sha: "9" * 40 }, { id: 1, head_sha: "1" * 40 }] : [])}' ;;
          *actions/runs/2/jobs*) printf '%s' '{"jobs": [{"name": "whether", "conclusion": "success"}]}' ;;
          *actions/runs/1/jobs*) printf '%s' '{"jobs": [{"name": "check", "conclusion": "success"}]}' ;;
          *compare/#{"1" * 40}...#{"4" * 40}*) printf '%s' '#{JSON.dump(commits: [{ sha: "2" * 40, commit: { message: "Change one\n\nmore" } }, { sha: "3" * 40, commit: { message: "Change two" } }])}' ;; *) exit 8 ;; esac | jq -r "$jq"
      SH
      env = { "PATH" => "#{at}/bin:/usr/bin:/bin:#{File.dirname(`which jq`.strip)}", "CALLS" => "#{at}/calls", "RUNNER_TEMP" => at, "GITHUB_REPOSITORY" => "o/r", "GITHUB_SHA" => "4" * 40, "GITHUB_STEP_SUMMARY" => "#{at}/summary" }
      said, _done = Open3.capture2e(env, "/bin/bash", "-e", "-c", red["run"], unsetenv_others: true)
      ok("    #{found ? "with" : "without"} a green run: it says so as an error and in the summary", said.include?("::error title=#{title}::Landed #{says}: #{names}") &&
         File.read("#{at}/summary").include?("### #{title}"), said)
    end
  end
end
end

# sanitizers.yml: skipped whether-only runs (conclusion "success", check skipped) must not reset the 20h window or deadlock the next run.
at_once do
  whether = SAN["jobs"]["whether"]["steps"][0]["run"]
  sha, old = "4" * 40, "1" * 40
  at = ->(hours) { (Time.now.utc - hours * 3600).strftime("%Y-%m-%dT%H:%M:%SZ") }
  cases = {
    "recent whether-only skipped runs behind a 21h-old check run with blood/ changes" => [
      0,
      [{ id: 30, head_sha: sha, conclusion: "success", created_at: at[3] },
       { id: 29, head_sha: sha, conclusion: "success", created_at: at[6] },
       { id: 28, head_sha: old, conclusion: "success", created_at: at[21] }],
      { 30 => [{ name: "whether", conclusion: "success" }, { name: "check", conclusion: "skipped" }],
        29 => [{ name: "whether", conclusion: "success" }],
        28 => [{ name: "whether", conclusion: "success" }, { name: "check", conclusion: "success" }] },
      2, "schedule", "yes", 3
    ],
    "a 10h-old real check failure behind a 2h-old skipped run still blocks" => [
      0,
      [{ id: 40, head_sha: sha, conclusion: "success", created_at: at[2] },
       { id: 39, head_sha: old, conclusion: "failure", created_at: at[10] }],
      { 40 => [{ name: "whether", conclusion: "success" }, { name: "check", conclusion: "skipped" }],
        39 => [{ name: "whether", conclusion: "success" }, { name: "check", conclusion: "failure" }] },
      2, "schedule", "", 2
    ],
    "a 22h-old real check run with no blood/ changes skips" => [
      0,
      [{ id: 50, head_sha: sha, conclusion: "success", created_at: at[3] },
       { id: 49, head_sha: old, conclusion: "success", created_at: at[22] }],
      { 50 => [{ name: "whether", conclusion: "success" }, { name: "check", conclusion: "skipped" }],
        49 => [{ name: "whether", conclusion: "success" }, { name: "check", conclusion: "success" }] },
      0, "schedule", "", 2
    ],
    "workflow_dispatch runs even after a recent check without inspecting jobs" => [
      0,
      [{ id: 60, head_sha: old, conclusion: "success", created_at: at[1] }],
      { 60 => [{ name: "whether", conclusion: "success" }, { name: "check", conclusion: "success" }] },
      0, "workflow_dispatch", "yes", 0
    ],
    "more than 20 skipped runs caps job lookups at 20 and runs" => [
      0,
      (1..25).map { |i| { id: 100 + i, head_sha: sha, conclusion: "success", created_at: at[i] } },
      (1..25).to_h { |i| [100 + i, [{ name: "whether", conclusion: "success" }, { name: "check", conclusion: "skipped" }]] },
      0, "schedule", "yes", 20
    ],
    "another run in progress blocks even workflow_dispatch" => [
      1, [], {}, 0, "workflow_dispatch", "", 0
    ]
  }
  cases.each do |what, (others, runs, jobs_by_id, changed, event, wants, max_job_calls)|
    Dir.mktmpdir("san-whether") do |dir|
      jobs_by_id.each { |id, list| File.write("#{dir}/jobs-#{id}.json", JSON.dump(jobs: list)) }
      stand_in("#{dir}/bin/gh", "gh", <<~SH)
        for ((i = 1; i <= $#; i++)); do [ "${!i}" != --jq ] || { i=$((i + 1)); jq="${!i}"; }; done
        case "$*" in
          *workflows/sanitizers.yml/runs*) printf '%s' '#{JSON.dump(workflow_runs: runs)}' ;;
          *actions/runs/*/jobs*) id=$(sed 's#.*/runs/\\([0-9]*\\)/jobs.*#\\1#' <<<"$*"); cat "#{dir}/jobs-$id.json" ;;
          *actions/runs?status=queued*) printf '%s' '#{JSON.dump(workflow_runs: Array.new(others) { |i| { id: 10 + i } })}' ;;
          *actions/runs?status=*) printf '%s' '{"workflow_runs": []}' ;;
          *compare/*) printf '%s' '#{JSON.dump(files: Array.new(changed) { |i| { filename: "blood/a#{i}.blood" } } + [{ filename: "docs/a.md" }])}' ;;
          *) exit 8 ;;
        esac | jq -r "$jq"
      SH
      env = { "PATH" => "#{dir}/bin:/usr/bin:/bin:#{File.dirname(`which jq`.strip)}", "CALLS" => "#{dir}/calls", "RUNNER_TEMP" => dir, "GITHUB_REPOSITORY" => "o/r",
              "GITHUB_SHA" => sha, "GITHUB_RUN_ID" => "99", "GITHUB_OUTPUT" => "#{dir}/out", "EVENT" => event }
      said, done = Open3.capture2e(env, "/bin/bash", "-e", "-c", whether, unsetenv_others: true)
      got = File.exist?("#{dir}/out") ? File.read("#{dir}/out")[/^run=(\w+)$/, 1].to_s : ""
      job_calls = File.exist?("#{dir}/calls") ? File.readlines("#{dir}/calls").grep(%r{/actions/runs/\d+/jobs}).size : 0
      ok("sanitizers.yml whether, #{what}: #{wants.empty? ? "skips" : "runs"}", done.success? && got == wants && job_calls == max_job_calls, "got=#{got.inspect}, job_calls=#{job_calls} (want #{max_job_calls})", said)
    end
  end
end

# slow.yml keeps main's database whenever what is kept on this Mac is behind main's blood/ or began from nothing too long ago, also while others run.
at_once do
  whether = SLOW["jobs"]["whether"]["steps"][0]["run"]
  hours = File.read("#{ROOT}/blood/scripts/facts.py")[/^FRESH_HOURS = (\d+)$/, 1]
  ok("slow.yml: what is kept is old after FRESH_HOURS of facts.py", hours && whether.include?("$((#{hours} * 3600))"), hours)
  sha, old = "4" * 40, "1" * 40
  now = Time.now.to_i
  { "nothing kept, while others run" => [nil, nil, 2, [old, "success"], 3, %w[keep]],
    "kept of this head, idle, the slow steps due" => [sha, now, 0, [old, "success"], 3, %w[run]],
    "kept of this head without cones, idle, the slow steps due" => [sha, now, 0, [old, "success"], 3, %w[cones run], nil, 3, false],
    "kept of this head without cones, while others run" => [sha, now, 2, [sha, "success"], 3, %w[cones], nil, 3, false],
    "kept of this head, began from nothing 21 hours ago" => [sha, now - 21 * 3600, 2, [sha, "success"], 3, %w[keep]],
    "kept of an older head 3 hours ago, with blood/ changed since, while others run" => [old, now, 2, [sha, "success"], 3, %w[keep], nil, 3],
    "kept of an older head an hour ago, with blood/ changed since, while others run" => [old, now, 2, [sha, "success"], 3, %w[adopt], nil, 1],
    "kept of an older head an hour ago, with blood/ changed since, and nothing else runs" => [old, now, 0, [sha, "success"], 3, %w[keep], nil, 1],
    "kept of an older head an hour ago that began from nothing 21 hours ago, while others run" => [old, now - 21 * 3600, 2, [sha, "success"], 3, %w[keep], nil, 1],
    "kept of an older head an hour ago, while others run, and slow.yml is run by hand" => [old, now, 2, [sha, "success"], 3, %w[keep], "workflow_dispatch", 1],
    "kept of an older head, nothing in blood/ changed since" => [old, now, 0, [sha, "success"], 0, %w[]],
    "this head was red" => [nil, nil, 0, [sha, "failure"], 3, %w[]],
    "this head was red, and slow.yml is run by hand" => [nil, nil, 0, [sha, "failure"], 3, %w[keep run], "workflow_dispatch"] }.each do |what, (head, fresh, others, (last, conclusion), changed, wants, event, made, coned)|
    Dir.mktmpdir("whether") do |dir|
      if head
        FileUtils.mkdir_p("#{dir}/home/Library/Caches/clawban-blood-kept/kept.1")
        File.symlink("kept.1", "#{dir}/home/Library/Caches/clawban-blood-kept/now")
        File.write("#{dir}/home/Library/Caches/clawban-blood-kept/kept.1/whole", "#{head}\n")
        File.write("#{dir}/home/Library/Caches/clawban-blood-kept/kept.1/fresh", "#{fresh}\n")
        File.utime(Time.now - (made || 3) * 3600, Time.now - (made || 3) * 3600, "#{dir}/home/Library/Caches/clawban-blood-kept/kept.1/whole")
        File.write("#{dir}/home/Library/Caches/clawban-blood-kept/kept.1/cones.json", "{}") unless coned == false
      end
      stand_in("#{dir}/bin/gh", "gh", <<~SH)
        for ((i = 1; i <= $#; i++)); do [ "${!i}" != --jq ] || { i=$((i + 1)); jq="${!i}"; }; done
        case "$*" in *workflows/slow.yml/runs*) printf '%s' '#{JSON.dump(workflow_runs: [{ id: 2, head_sha: sha, conclusion: "success" }, { id: 1, head_sha: last, conclusion: conclusion }])}' ;;
          *actions/runs/2/jobs*) printf '%s' '{"jobs": [{"name": "whether", "conclusion": "success"}]}' ;;
          *actions/runs/1/jobs*) printf '%s' '#{JSON.dump(jobs: [{ name: "check", conclusion: conclusion }])}' ;;
          *actions/runs?status=queued*) printf '%s' '#{JSON.dump(workflow_runs: Array.new(others) { |i| { id: 10 + i } })}' ;; *actions/runs?status=*) printf '%s' '{"workflow_runs": []}' ;;
          *compare/*) printf '%s' '#{JSON.dump(files: Array.new(changed) { |i| { filename: "blood/a#{i}.blood" } } + [{ filename: "docs/a.md" }])}' ;; *) exit 8 ;; esac | jq -r "$jq"
      SH
      env = { "PATH" => "#{dir}/bin:/usr/bin:/bin:#{File.dirname(`which jq`.strip)}", "CALLS" => "#{dir}/calls", "RUNNER_TEMP" => dir, "HOME" => "#{dir}/home", "GITHUB_REPOSITORY" => "o/r",
              "GITHUB_SHA" => sha, "GITHUB_RUN_ID" => "99", "GITHUB_OUTPUT" => "#{dir}/out", "EVENT" => event || "workflow_run" }
      said, done = Open3.capture2e(env, "/bin/bash", "-e", "-c", whether, unsetenv_others: true)
      got = File.exist?("#{dir}/out") ? File.read("#{dir}/out").lines.map { |one| (said_ = one.match(/^(\w+)=(yes|adopt)$/)) && (said_[2] == "yes" ? said_[1] : said_[2]) }.compact.sort : []
      ok("  #{what}: #{wants.empty? ? "neither" : wants.join(" and ")}", done.success? && got == wants, got, said)
    end
  end
end

# slow.yml may starve on a busy Mac: Release's summary says so when it has had no result for a day while what it is about changed.
at_once do
  keeps = FLOW["jobs"]["check"]["steps"].find { |one| one["name"] == "Whether the slow steps keep up" }
  ok("release.yml: whether the slow steps keep up is looked at after the plan, whatever came before, and holds up nothing",
     keeps && keeps["if"] == "always()" && keeps["continue-on-error"] == true && FLOW["jobs"]["check"]["steps"].index(keeps) > FLOW["jobs"]["check"]["steps"].index { |one| one["id"] == "plan" }, keeps)
  at = ->(hours) { (Time.now.utc - hours * 3600).strftime("%Y-%m-%dT%H:%M:%SZ") }
  fresh = [{ id: 90, head_sha: "1" * 40, conclusion: "success", updated_at: at[1] }]
  { "slow.yml" => ["slow steps", 24], "sanitizers.yml" => ["sanitizers", 48] }.each do |file, (name, hours)|
    # The other one has a result of an hour ago, so it says nothing.
    other = file == "slow.yml" ? "sanitizers.yml" : "slow.yml"
    { "#{hours + 6} hours ago, with changes in blood/ since" => [[{ id: 10, head_sha: "4" * 40, conclusion: "success", updated_at: at[1] }, { id: 11, head_sha: "1" * 40, conclusion: "success", updated_at: at[hours + 6] }], 3, "The #{name} on main last ended #{hours + 6} hours ago, on 1111111111, and 3 files in blood/"],
      "#{hours - 2} hours ago" => [[{ id: 11, head_sha: "1" * 40, conclusion: "failure", updated_at: at[hours - 2] }], 3, nil],
      "#{hours + 6} hours ago, but nothing in blood/ changed since" => [[{ id: 11, head_sha: "1" * 40, conclusion: "success", updated_at: at[hours + 6] }], 0, nil],
      "only a cancelled one, never with a result" => [[{ id: 10, head_sha: "4" * 40, conclusion: "success", updated_at: at[1] }, { id: 12, head_sha: "1" * 40, conclusion: "cancelled", updated_at: at[1] }], 3, "The #{name} on main have never ended with a result"],
      "GitHub doesn't answer" => [nil, 3, nil] }.each do |what, (runs, changed, says)|
      Dir.mktmpdir("keeps") do |dir|
        stand_in("#{dir}/bin/gh", "gh", <<~SH)
          for ((i = 1; i <= $#; i++)); do [ "${!i}" != --jq ] || { i=$((i + 1)); jq="${!i}"; }; done
          #{runs ? "" : "case \"$*\" in *workflows/#{file}/runs*) exit 1 ;; esac"}
          case "$*" in *workflows/#{file}/runs*) printf '%s' '#{JSON.dump(workflow_runs: runs || [])}' ;; *workflows/#{other}/runs*) printf '%s' '#{JSON.dump(workflow_runs: fresh)}' ;;
            *actions/runs/10/jobs*) printf '%s' '{"jobs": [{"name": "whether", "conclusion": "success"}]}' ;;
            *actions/runs/11/jobs*) printf '%s' '#{JSON.dump(jobs: [{ name: "check", conclusion: (runs && runs.find { |r| r[:id] == 11 } || {})[:conclusion] || "success" }])}' ;;
            *actions/runs/90/jobs*) printf '%s' '{"jobs": [{"name": "check", "conclusion": "success"}]}' ;;
            *compare/#{"1" * 40}...#{"4" * 40}*) printf '%s' '#{JSON.dump(files: Array.new(changed) { |i| { filename: "blood/a#{i}.blood" } } + [{ filename: "docs/a.md" }, { filename: ".github/workflows/a.yml" }, { filename: "scripts/a.sh" }])}' ;; *) exit 8 ;; esac | jq -r "$jq"
        SH
        # Main's check from nothing is an hour old.
        FileUtils.mkdir_p("#{dir}/home/Library/Caches/clawban-blood-kept/kept.1")
        File.symlink("kept.1", "#{dir}/home/Library/Caches/clawban-blood-kept/now")
        File.write("#{dir}/home/Library/Caches/clawban-blood-kept/kept.1/fresh", "#{Time.now.to_i - 3600}\n")
        env = { "PATH" => "#{dir}/bin:/usr/bin:/bin:#{File.dirname(`which jq`.strip)}", "CALLS" => "#{dir}/calls", "RUNNER_TEMP" => dir, "HOME" => "#{dir}/home", "GITHUB_REPOSITORY" => "o/r", "GITHUB_SHA" => "4" * 40, "GITHUB_STEP_SUMMARY" => "#{dir}/summary" }
        said, done = Open3.capture2e(env, "/bin/bash", "-e", "-c", keeps["run"], unsetenv_others: true)
        summary = File.exist?("#{dir}/summary") ? File.read(dir + "/summary") : ""
        ok("  #{file}, its last result #{what}: #{says ? "a warning, and the summary says so" : "nothing is said"}", done.success? &&
           (says ? said.include?("::warning title=The #{name} don't keep up::#{says}") && said.scan("::warning").size == 1 && summary.include?("### The #{name} don't keep up") : !said.include?("::warning") && summary.empty?), said, summary)
      end
    end
  end
end

# Release's summary names main's check from nothing when it is over a day old, or nothing of it is kept.
at_once do
  keeps = FLOW["jobs"]["check"]["steps"].find { |one| one["name"] == "Whether the slow steps keep up" }
  fresh = [{ id: 90, head_sha: "1" * 40, conclusion: "success", updated_at: (Time.now.utc - 3600).strftime("%Y-%m-%dT%H:%M:%SZ") }]
  { "an hour old" => [1, nil], "25 hours old" => [25, "Main's check from nothing last began 25 hours ago"],
    "never green, or thrown away" => [nil, "Nothing of main's check from nothing is kept on this Mac: its last run was red, or none has been green yet"] }.each do |what, (hours, says)|
    Dir.mktmpdir("fresh") do |dir|
      if hours
        FileUtils.mkdir_p("#{dir}/home/Library/Caches/clawban-blood-kept/kept.1")
        File.symlink("kept.1", "#{dir}/home/Library/Caches/clawban-blood-kept/now")
        File.write("#{dir}/home/Library/Caches/clawban-blood-kept/kept.1/fresh", "#{Time.now.to_i - hours * 3600 - 60}\n")
      end
      stand_in("#{dir}/bin/gh", "gh", <<~SH)
        for ((i = 1; i <= $#; i++)); do [ "${!i}" != --jq ] || { i=$((i + 1)); jq="${!i}"; }; done
        case "$*" in *workflows/*/runs*) printf '%s' '#{JSON.dump(workflow_runs: fresh)}' ;;
          *actions/runs/90/jobs*) printf '%s' '{"jobs": [{"name": "check", "conclusion": "success"}]}' ;; *) exit 8 ;; esac | jq -r "$jq"
      SH
      env = { "PATH" => "#{dir}/bin:/usr/bin:/bin:#{File.dirname(`which jq`.strip)}", "CALLS" => "#{dir}/calls", "RUNNER_TEMP" => dir, "HOME" => "#{dir}/home", "GITHUB_REPOSITORY" => "o/r", "GITHUB_SHA" => "4" * 40, "GITHUB_STEP_SUMMARY" => "#{dir}/summary" }
      said, done = Open3.capture2e(env, "/bin/bash", "-e", "-c", keeps["run"], unsetenv_others: true)
      ok("release.yml: main's check from nothing #{what}: #{says ? "a warning" : "nothing is said"}", done.success? &&
         (says ? said.include?("::warning title=The check from nothing doesn't keep up::#{says}") && said.scan("::warning").size == 1 : !said.include?("::warning")), said)
    end
  end
end

# The beta is built from nothing: nothing that the job that publishes runs, and no script of the build, takes from the kept database, and the
# release's check doesn't either.
at_once do
  release = FLOW["jobs"]["release"]
  scripts = Dir[*%w[blood/pack/* scripts/ci-*-plan.sh blood/scripts/pack/signed.sh].map { |one| "#{ROOT}/#{one}" }].select { |one| File.file?(one) && File.binread(one).match?(/clawban-blood-kept|kept take|kept\(/n) && !one.end_with?("/toolchain.sh") }
  check = File.read("#{ROOT}/blood/scripts/check.sh")
  ok("the job that publishes and the scripts that build the beta know nothing of the kept database, and check.sh --release takes none",
     !release.to_s.match?(/kept/i) && scripts.empty? && check.match?(/^case "\$\{1:-\}" in --all \| --release \| --sanitizers \| --slow\) ;; \*\) took="\$\(scripts\/facts\.py kept take/), scripts)
end

# Copies of the older app that come late still get the build that their last signed file names, by its address.
at_once do
  ours = Dir[*%w[.github/workflows/* scripts/**/* blood/pack/* blood/scripts/**/*].map { |one| "#{ROOT}/#{one}" }].select { |one| File.file?(one) } - [File.expand_path(__FILE__)]
  gone = ours.select { |one| File.binread(one).match?(/release\s+delete|delete-asset|cleanup-tag|(-X|--method)[ =]?['"]?DELETE|push\s[^\n]*(--delete|\s-d\s|\s:refs)/n) }
  ok("no script of ours deletes a release, a file of one or a tag", ours.size > 50 && gone.empty?, ours.size, gone)
end

said = $all.map { "" }
todo = (0...$all.size).to_a
4.times.map { Thread.new { while (i = todo.shift) do Thread.current[:said] = said[i] = +""; $all[i].call end } }.each(&:join)
Thread.current[:said] = +""
shared = Dir["#{PROGRAMS}/*"].reject { |one| one.end_with?(".new") }
ok("no world wrote into a program that it had as a link", shared.size > 10 && shared.all? { |one| Digest::SHA256.file(one).hexdigest == File.basename(one) }, shared.size)
puts said, Thread.current[:said]
exit $failed
