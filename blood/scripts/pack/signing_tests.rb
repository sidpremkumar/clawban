#!/usr/bin/ruby
# What proofs/signtrial/trial.sh and scripts/pack/signed.sh say on Macs that differ in what they let run. Both scripts are the real ones. Blood,
# codesign and the engine are stand-ins, so nothing is built or signed, and no certificate is looked for. Usage: signing_tests.rb
require "tmpdir"; require "fileutils"; require "open3"
BLOOD = File.expand_path("../..", __dir__)
SHA1, TEAM = "0123456789ABCDEF0123456789ABCDEF01234567", "ZZZZZ99999"
$failed = 0
def ok(what, right, said)
  puts "#{right ? "ok   " : "FAIL "} #{what}"
  return if right
  $failed = 1; puts said.gsub(/^/, "        ")[0, 4000]
end

def script(path, text)
  FileUtils.mkdir_p(File.dirname(path)); File.write(path, text); File.chmod(0o755, path)
end

Dir.mktmpdir("sign", "/private/tmp") do |at|
  %w[proofs/signtrial/trial.sh scripts/pack/signed.sh].each { |one| FileUtils.mkdir_p(File.dirname("#{at}/#{one}")); FileUtils.cp("#{BLOOD}/#{one}", "#{at}/#{one}") }
  FileUtils.mkdir_p("#{at}/build")
  env = { "PATH" => "#{at}/bin:/usr/bin:/bin:/usr/sbin:/sbin", "TRIAL_IN" => at, "SIGNED_IN" => at }

  # The program in A ends as in $END_A, the one in B as in $END_B.
  script("#{at}/bin/blood", "#!/bin/bash\nprintf '#!/bin/bash\\ncase \"$0\" in */A/*) is=$END_A ;; *) is=$END_B ;; esac\\n[[ $is != -* ]] || kill \"$is\" $$\\nexit \"$is\"\\n' >\"${@: -1}\"; chmod 755 \"${@: -1}\"\n")
  # Notes beside what it signs how it did.
  script("#{at}/bin/codesign", "#!/bin/bash\n[ ! -f \"${@: -1}\" ] || echo \"$*\" >\"${@: -1}.signed\"\n")
  script("#{at}/pack/sparkle.sh", "#!/bin/bash\nmkdir -p '#{at}/sparkle/Sparkle.framework'; echo '#{at}/sparkle'\n")
  script("#{at}/proofs/signtrial/entitlements.sh", "#!/bin/bash\n[[ \"$1\" = */C.app ]] || exit 0\nsed 's/.*security.\\([^<]*\\)<.*/\\1 (NEVER)/' \"${1%/*}/bad.plist\"; echo 'signtrial arm64: no hardened runtime'; exit 1\n")
  [["0", "1", 0, "ANSWER: it loads without the entitlement"], ["0", "0", 10, "NO ANSWER: this Mac doesn't tell the two apart"], ["0", "-9", 1, "STOP: B ended with 137"], ["0", "-ALRM", 1, "STOP: B ended with 142"],
   ["0", "2", 1, "STOP: B ended with 2"], ["1", "1", 1, "STOP: it does not load"], ["1", "0", 1, "STOP: it does not load"]].each do |a, b, code, last|
    said, done = Open3.capture2e(env.merge("END_A" => a, "END_B" => b), "#{at}/proofs/signtrial/trial.sh", SHA1)
    ok("the trial, A ends with #{a} and B with #{b}: #{last}", done.exitstatus == code && said.lines.last.to_s.start_with?(last) && !said.include?(SHA1), "exit #{done.exitstatus}\n#{said}")
  end

  # The pair: made as above, looked at, kept, and neither started. $WRONG is what the look at B finds.
  wrong = "WRONG Autoupdate x86_64: com.apple.application-identifier\nWRONG Autoupdate arm64: com.apple.application-identifier\nWRONG 2 teams, or none"
  script("#{at}/proofs/signtrial/entitlements.sh", "#!/bin/bash\nif [[ \"$1\" = */A/* ]]; then echo \"${WRONG_A:-ok: 11 checked, one team}\"; [ -z \"${WRONG_A:-}\" ]; else [ -z \"$WRONG\" ] || { echo \"$WRONG\"; exit 1; }; fi\n")
  pair = ->(more = {}, args = [SHA1]) do
    FileUtils.rm_rf("#{at}/kept"); FileUtils.mkdir("#{at}/kept"); FileUtils.touch("#{at}/kept/old") if more["OLD"]
    said, done = Open3.capture2e(env.merge("END_A" => "-9", "END_B" => "-9", "WRONG" => wrong, "TRIAL_PAIR" => "#{at}/kept").merge(more), "#{at}/proofs/signtrial/trial.sh", *args)
    [said, done.exitstatus]
  end
  said, code = pair.call
  sum = `shasum -a 256 #{at}/kept/pair.zip`.split.first
  names = `zipinfo -1 #{at}/kept/pair.zip`.lines(chomp: true)
  ok("a pair is kept with its sum, which is said, too, and neither is started", code == 0 && Dir.children("#{at}/kept").sort == %w[SHA256SUMS pair.zip] && File.read("#{at}/kept/SHA256SUMS") == "#{sum}  pair.zip\n" && said.lines.count("#{sum}  pair.zip\n") == 1 && said !~ /exit \d/ && said.lines.last == "PAIR: both are kept, and neither was started\n", said)
  ok("  it holds the two apps and nothing beside them", names.all? { |one| one.match?(%r{\A[AB]/(Signtrial\.app/.*)?\z}) } && %w[A B].all? { |one| names.include?("#{one}/Signtrial.app/Contents/MacOS/signtrial") }, names.join("\n"))
  [["nothing is wrong with B", { "WRONG" => "" }], ["B is wrong in another way", { "WRONG" => "#{wrong}\nWRONG signtrial arm64: no hardened runtime" }], ["B is wrong in fewer ways", { "WRONG" => wrong.lines.first }],
   ["something is wrong with A", { "WRONG_A" => "WRONG 2 teams, or none" }], ["there is something in the folder", { "OLD" => "1" }], ["there is no certificate", {}, []]].each do |what, more, args|
    said, code = pair.call(more, args || [SHA1])
    ok("#{what}: no pair", code == 1 && !File.exist?("#{at}/kept/pair.zip"), "exit #{code}\n#{said}")
  end

  # The engine refuses macOS's nc. The program beside it asks nobody: how it is signed says what comes of it, and $FAKE and $NOBODY what comes of the
  # one that only says it is of the team, and of the one that nobody's certificate signed.
  script("#{at}/build/engine-trial", "#!/usr/bin/ruby\nrequire 'socket'\nDir.mkdir(ENV['CLAWBAN_HOME'])\nserver = UNIXServer.new(ENV['CLAWBAN_HOME'] + '/engine.sock')\nloop { one = server.accept; one.puts 'a'; one.gets; one.puts 'b'; one.gets; one.puts \"I don't take that from this program\"; one.close }\n")
  script("#{at}/build/engine-rounds", <<~'SH')
    #!/bin/bash
    how="$(cat "$0.signed")" taken='{"Page":1}' refused="I don't take that from this program"
    . "${0%/*/*}/../mac"
    case "$how" in
        *--team-identifier*) is="$FAKE" ;;
        *"--sign - "*) is="$NOBODY" ;;
        *--entitlements* | *"--force --timestamp=none --identifier trial.Clawban --sign"*) is=refused ;;
        *) is=taken ;;
    esac
    [ "$is" != killed ] || kill -9 $$
    echo "${!is}"
  SH
  [["killed", "refused", true], ["refused", "refused", true], ["taken", "refused", false], ["killed", "killed", false], ["killed", "taken", false]].each do |fake, nobody, good|
    File.write("#{at}/mac", "FAKE=#{fake} NOBODY=#{nobody}\n")
    said, done = Open3.capture2e(env, "#{at}/scripts/pack/signed.sh", "--built", SHA1, TEAM)
    wrong = said.lines.grep(/^(FAIL|STOP)/)
    ok("one that only says it is of the team is #{fake}, one that nobody signed is #{nobody}: that is #{good ? "right" : "wrong"}",
       done.exitstatus == (good ? 0 : 1) && wrong.size == (good ? 0 : 1) && said.lines.grep(/^(ok|FAIL)/).size == 10 && !said.include?(SHA1), "exit #{done.exitstatus}\n#{said}")
  end
end
exit $failed
