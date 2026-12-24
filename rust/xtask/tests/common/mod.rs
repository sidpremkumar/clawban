#![allow(dead_code)]
//! Shared throwaway git-repo test harness for `clawban-xtask` integration tests.

pub mod scripts;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use tempfile::TempDir;

pub struct CmdOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

#[expect(
    clippy::disallowed_methods,
    reason = "integration test harness reads PATH and CLAWBAN_ED25519_CACHE"
)]
pub fn host_env(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

#[expect(
    clippy::disallowed_methods,
    reason = "integration test harness computes fake cert expiry timestamps"
)]
pub fn now_unix_secs() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after unix epoch")
            .as_secs(),
    )
    .expect("unix secs fit in i64")
}

#[expect(
    clippy::disallowed_methods,
    reason = "integration test harness runs release scripts and tools in throwaway repos"
)]
pub fn run_cmd<S: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    args: &[S],
    env: Option<&BTreeMap<String, String>>,
    check: bool,
) -> CmdOutput {
    let mut cmd = Command::new(&program);
    cmd.args(args);
    if let Some(vars) = env {
        cmd.env_clear();
        for (k, v) in vars {
            cmd.env(k, v);
        }
    }
    let out = cmd.output().unwrap_or_else(|e| {
        panic!("failed to execute {:?}: {e}", program.as_ref());
    });
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    if check && code != 0 {
        panic!(
            "{:?} failed ({code}):\nstdout: {stdout}\nstderr: {stderr}",
            program.as_ref()
        );
    }
    CmdOutput {
        code,
        stdout,
        stderr,
    }
}

pub fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR is `<repo>/rust/xtask`
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("rust dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

pub fn xtask_bin() -> &'static str {
    env!("CARGO_BIN_EXE_clawban-xtask")
}

fn developer_dir() -> &'static str {
    static DEV_DIR: OnceLock<String> = OnceLock::new();
    DEV_DIR.get_or_init(|| {
        run_cmd("/usr/bin/xcode-select", &["-p"], None, true)
            .stdout
            .trim()
            .to_owned()
    })
}

pub fn write_executable(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, contents).expect("write executable");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod 755");
}

pub fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("mkdir dst");
    for entry in fs::read_dir(src).expect("read_dir src") {
        let entry = entry.expect("entry");
        let target = dst.join(entry.file_name());
        if entry.file_type().expect("file_type").is_dir() {
            copy_dir_recursive(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy file");
        }
    }
}

pub struct RepoTest {
    _temp: TempDir,
    pub dir: PathBuf,
    pub repo: PathBuf,
    pub home: PathBuf,
    pub env: BTreeMap<String, String>,
}

impl RepoTest {
    pub fn new() -> Self {
        let temp = tempfile::Builder::new()
            .prefix("clawban-scripts-")
            .tempdir()
            .expect("create tempdir");
        let dir = fs::canonicalize(temp.path()).expect("canonicalize tempdir");
        let repo = dir.join("repo");
        let home = dir.join("home");
        fs::create_dir_all(&repo).expect("mkdir repo");
        fs::create_dir_all(&home).expect("mkdir home");

        let mut env = BTreeMap::new();
        env.insert("HOME".to_owned(), home.to_string_lossy().into_owned());
        env.insert("PATH".to_owned(), host_env("PATH").unwrap_or_default());
        env.insert("TMPDIR".to_owned(), dir.to_string_lossy().into_owned());
        env.insert("GIT_CONFIG_NOSYSTEM".to_owned(), "1".to_owned());
        env.insert("DEVELOPER_DIR".to_owned(), developer_dir().to_owned());
        env.insert("CLAWBAN_XTASK".to_owned(), xtask_bin().to_owned());
        let ed25519_cache = host_env("CLAWBAN_ED25519_CACHE").unwrap_or_else(|| {
            repo_root()
                .join("rust/target/ed25519-cache")
                .to_string_lossy()
                .into_owned()
        });
        env.insert("CLAWBAN_ED25519_CACHE".to_owned(), ed25519_cache);

        let this = Self {
            _temp: temp,
            dir,
            repo,
            home,
            env,
        };
        this.git(&["init", "-q", "-b", "main"]);
        this.git(&["config", "user.email", "test@clawban.local"]);
        this.git(&["config", "user.name", "Clawban Test"]);
        this
    }

    pub fn git(&self, args: &[&str]) -> String {
        let repo_str = self.repo.to_string_lossy().into_owned();
        let mut full = vec!["-C".to_owned(), repo_str];
        full.extend(args.iter().map(|s| (*s).to_owned()));
        run_cmd("git", &full, Some(&self.env), true)
            .stdout
            .trim()
            .to_owned()
    }

    pub fn commit(&self, message: &str, files: &[&str]) -> String {
        for file in files {
            let path = self.repo.join(file);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("mkdir parent");
            }
            let mut out = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .expect("open commit file");
            writeln!(out, "{message}").expect("append commit line");
            self.git(&["add", file]);
        }
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "--short", "HEAD"])
    }
}
