//! Throwaway repo harness with fake `gh`, `security`, `openssl` and helper scripts (no Python).

use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use super::{
    CmdOutput, RepoTest, copy_dir_recursive, now_unix_secs, repo_root, run_cmd, write_executable,
};

pub const FAKE_GH: &str = r#"#!/bin/sh
set -eu
folder="$(cd "$(dirname "$0")" && pwd)"
printf '%s\n' "$*" >> "$folder/calls"
releases="$folder/releases.json"
find_jq_arg() {
  while [ $# -gt 0 ]; do
    if [ "$1" = "--jq" ]; then printf '%s' "$2"; return 0; fi
    shift
  done
  return 1
}
find_dir_arg() {
  while [ $# -gt 0 ]; do
    if [ "$1" = "--dir" ]; then printf '%s' "$2"; return 0; fi
    shift
  done
  return 1
}
case "${1:-} ${2:-}" in
  "api "*/releases/latest)
    /usr/bin/jq '[.[] | select(.prerelease | not)][0]' "$releases" > "$folder/latest.json"
    query="$(find_jq_arg "$@")"
    exec /usr/bin/jq -r "$query" "$folder/latest.json"
    ;;
  "api "*)
    query="$(find_jq_arg "$@")"
    exec /usr/bin/jq -r "$query" "$releases"
    ;;
  "pr list")
    query="$(find_jq_arg "$@")"
    exec /usr/bin/jq -r "$query" "$folder/prs.json"
    ;;
  "release view")
    tag="$3"
    exec /usr/bin/jq -r --arg tag "$tag" '.[] | select(.tag_name == $tag).body' "$releases"
    ;;
  "release download")
    dir="$(find_dir_arg "$@")"
    cp "$folder/appcast.xml" "$dir/"
    cp "$folder/stable.json" "$dir/"
    exit 0
    ;;
  "auth status")
    exit 0
    ;;
  *)
    echo "unexpected gh $*" >&2
    exit 1
    ;;
esac
"#;

pub const FAKE_RUNE: &str = r#"#!/bin/sh
set -eu
out_dir="" bin_path="" version="" build_version=""
while [ $# -gt 0 ]; do
  case "$1" in
    --out-dir) out_dir="$2"; shift 2 ;;
    --bin-path) bin_path="$2"; shift 2 ;;
    --version) version="$2"; shift 2 ;;
    --build-version) build_version="$2"; shift 2 ;;
    *) shift ;;
  esac
done
contents="$out_dir/Clawban.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp "$bin_path" "$contents/MacOS/clawban"
printf 'icon' > "$contents/Resources/AppIcon.icns"
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>clawban</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$build_version</string>
  <key>CFBundleURLTypes</key><array><dict><key>CFBundleURLSchemes</key><array><string>x</string></array></dict></array>
</dict>
</plist>
PLIST
"#;

pub struct ScriptsTest {
    pub base: RepoTest,
    pub gh_dir: PathBuf,
}

impl ScriptsTest {
    pub fn new() -> Self {
        let mut base = RepoTest::new();
        let root = repo_root();
        let files = [
            "scripts/ci-release-plan.sh",
            "scripts/ci-promote-plan.sh",
            "scripts/ci-ios-plan.sh",
            "project.yml",
            "rust/apps/mac/rune.toml",
            "rust/scripts/ed25519.swift",
            "rust/scripts/ed25519.sh",
            "rust/scripts/bundle-mac.sh",
            "rust/scripts/signing-identity.sh",
            "rust/scripts/xtask.sh",
            "rust/scripts/update-lab.sh",
            "scripts/install.sh",
        ];
        for file in files {
            let dst = base.repo.join(file);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent).expect("mkdir parent");
            }
            fs::copy(root.join(file), &dst).expect("copy script");
        }
        copy_dir_recursive(&root.join("scripts/rune"), &base.repo.join("scripts/rune"));
        base.git(&["add", "."]);
        base.git(&["commit", "-q", "-m", "Scripts"]);

        let gh_dir = base.dir.join("gh-bin");
        fs::create_dir_all(&gh_dir).expect("mkdir gh-bin");
        write_executable(&gh_dir.join("gh"), FAKE_GH);

        let orig_path = base.env.get("PATH").cloned().unwrap_or_default();
        base.env.insert(
            "PATH".to_owned(),
            format!("{}:{orig_path}", gh_dir.display()),
        );

        let this = Self { base, gh_dir };
        this.releases(&json!([]));
        this.pull_requests(&json!([]));
        this
    }

    pub fn releases(&self, value: &Value) {
        fs::write(
            self.gh_dir.join("releases.json"),
            serde_json::to_string(value).expect("json"),
        )
        .expect("write releases.json");
    }

    pub fn pull_requests(&self, value: &Value) {
        fs::write(
            self.gh_dir.join("prs.json"),
            serde_json::to_string(value).expect("json"),
        )
        .expect("write prs.json");
    }

    pub fn calls(&self) -> Vec<String> {
        let log = self.gh_dir.join("calls");
        if !log.exists() {
            return Vec::new();
        }
        fs::read_to_string(log)
            .expect("read calls")
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub fn script(&self, name: &str, args: &[&str], extra_env: &[(&str, &str)]) -> CmdOutput {
        let mut env = self.base.env.clone();
        for (k, v) in extra_env {
            env.insert((*k).to_owned(), (*v).to_owned());
        }
        run_cmd(
            self.base.repo.join("scripts").join(name),
            args,
            Some(&env),
            false,
        )
    }

    pub fn save(&self, message: &str) {
        self.base.git(&["add", "."]);
        self.base.git(&["commit", "-q", "-m", message]);
    }

    pub fn tool(&self, name: &str, contents: &str) {
        write_executable(&self.gh_dir.join(name), contents);
    }

    /// Fakes `security` and `openssl` with `(sha1, name, team, expiry_days_from_now)`.
    pub fn certificates(&self, listed: &[(&str, &str, &str, i64)]) {
        let now = now_unix_secs();
        let mut identities = Vec::new();
        let mut sha_list = Vec::new();

        // Clean any prior cert files so stale entries aren't read.
        if let Ok(entries) = fs::read_dir(&self.gh_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if name.to_string_lossy().starts_with("cert-") {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }

        for (index, &(sha1, name, team, days)) in listed.iter().enumerate() {
            identities.push(format!("  {}) {sha1} \"{name}\"", index + 1));
            let expiry = format_openssl_gmt(now + days * 86_400);
            let colons: Vec<&str> = sha1
                .as_bytes()
                .chunks(2)
                .map(|c| std::str::from_utf8(c).expect("ascii hex"))
                .collect();
            let pem_desc = format!(
                "sha1 Fingerprint={}\nnotAfter={expiry}\nsubject=\n    commonName                = {name}\n    organizationalUnitName    = {team}\n",
                colons.join(":")
            );
            fs::write(self.gh_dir.join(format!("cert-{sha1}.txt")), pem_desc)
                .expect("write cert desc");
            if !sha_list.contains(&sha1) {
                sha_list.push(sha1);
            }
        }
        identities.push(format!("     {} valid identities found", listed.len()));
        fs::write(
            self.gh_dir.join("identities"),
            format!("{}\n", identities.join("\n")),
        )
        .expect("write identities");
        fs::write(
            self.gh_dir.join("cert-shas"),
            if sha_list.is_empty() {
                String::new()
            } else {
                format!("{}\n", sha_list.join("\n"))
            },
        )
        .expect("write cert-shas");

        self.tool(
            "security",
            r#"#!/bin/sh
set -eu
folder="$(cd "$(dirname "$0")" && pwd)"
if [ "$#" -eq 4 ] && [ "$1" = "find-identity" ] && [ "$2" = "-v" ] && [ "$3" = "-p" ] && [ "$4" = "codesigning" ]; then
  cat "$folder/identities"
elif [ "$#" -eq 5 ] && [ "$1" = "find-certificate" ] && [ "$2" = "-a" ] && [ "$3" = "-c" ] && [ "$5" = "-p" ]; then
  while IFS= read -r sha; do
    [ -n "$sha" ] || continue
    printf -- '-----BEGIN CERTIFICATE-----\n%s\n-----END CERTIFICATE-----\n' "$sha"
  done < "$folder/cert-shas"
else
  echo "unexpected security $*" >&2
  exit 1
fi
"#,
        );
        self.tool(
            "openssl",
            r#"#!/bin/sh
set -eu
folder="$(cd "$(dirname "$0")" && pwd)"
sha="$(sed -n '2p')"
cat "$folder/cert-$sha.txt"
"#,
        );
    }

    pub fn key(&self, name: &str, len: usize) -> PathBuf {
        let path = self.base.dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("mkdir key parent");
        }
        let mut bytes = vec![0u8; len];
        // Deterministic unique bytes per file path so keys are distinct and need no extra RNG crate.
        let mut seed = now_unix_secs() as u64 ^ (len as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for b in name.bytes() {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(u64::from(b));
        }
        for slot in &mut bytes {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            *slot = (seed >> 56) as u8;
        }
        fs::write(&path, format!("{}\n", STANDARD.encode(bytes))).expect("write key");
        path
    }

    pub fn default_key(&self, len: usize) -> PathBuf {
        self.key("home/.clawban-release/sparkle-ed25519.key", len)
    }

    pub fn public_key(&self, key: &Path) -> String {
        run_cmd(
            self.base.repo.join("rust/scripts/ed25519.sh"),
            &["public", key.to_str().expect("utf8 key path")],
            Some(&self.base.env),
            true,
        )
        .stdout
        .trim()
        .to_owned()
    }

    pub fn trust(&self, public: &str) {
        fs::write(
            self.base.repo.join("scripts/rune/manifest-key.pub"),
            format!("# A comment\n{public}\n"),
        )
        .expect("write manifest-key.pub");
    }

    pub fn sparkle_trusts(&self, public: &str) {
        let project = self.base.repo.join("project.yml");
        let text = fs::read_to_string(&project).expect("read project.yml");
        let replaced = replace_yaml_value(&text, "SUPublicEDKey:", public);
        fs::write(&project, replaced).expect("write project.yml");
    }
}

pub fn replace_yaml_value(text: &str, key: &str, new_val: &str) -> String {
    text.lines()
        .map(|line| {
            if let Some(pos) = line.find(key) {
                format!("{}{key} {new_val}", &line[..pos])
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

pub fn read_project_field(project_text: &str, key: &str) -> String {
    project_text
        .lines()
        .find_map(|line| {
            let trimmed = line.trim();
            let rest = trimmed.strip_prefix(key)?;
            Some(rest.trim().trim_matches('"').to_owned())
        })
        .unwrap_or_else(|| panic!("{key} not found in project.yml"))
}

/// Format Unix seconds as OpenSSL `notAfter` GMT string (`Mon DD HH:MM:SS YYYY GMT`).
fn format_openssl_gmt(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days);
    let mon = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][(month - 1) as usize];
    format!("{mon} {day:2} {hour:02}:{min:02}:{sec:02} {year} GMT")
}

/// Howard Hinnant's `civil_from_days` inverse algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + i64::from(m <= 2);
    (y, m as u32, d as u32)
}
