//! Where the app says how to reach it, and which token to show.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use rustix::fs::{FileType, Mode, OFlags};
use serde::Deserialize;

const SHIPPED_PORT: u16 = 47821;
const MOST_TOKEN: u64 = 4096;
/// As many as macOS follows.
const MOST_LINKS: u8 = 32;

/// What the environment says. `main` reads it, nothing else.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub home: Option<PathBuf>,
    /// `CLAWBAN_HOME`
    pub root: Option<PathBuf>,
    /// `CLAWBAN_MCP_CONFIG`
    pub config: Option<PathBuf>,
    /// `CLAWBAN_TOKEN_FILE`. Set but empty still means the caller has a token of its own.
    pub token_file: Option<PathBuf>,
    /// `T3CODE_THREAD_ID`
    pub thread: Option<String>,
    /// `CLAWBAN_AGENT_ID`
    pub agent: Option<String>,
    /// `REX_BLOCK`
    pub block: Option<String>,
}

/// Which Clawban this bridge was built with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    /// It never touches the shipped app's folder or port, whatever the environment says.
    Dev,
    /// The shipped app's own.
    Release,
}

impl Build {
    const fn folder(self) -> &'static str {
        match self {
            Self::Dev => "Clawban-RuneDev",
            Self::Release => "Clawban",
        }
    }
}

/// Why the app can't be asked. The agent reads it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("HOME isn't set, so Clawban's folder can't be found. Set CLAWBAN_HOME.")]
    NoHome,
    #[error(
        "This is a development build's bridge. It doesn't talk to the installed Clawban ({0})."
    )]
    Shipped(PathBuf),
    #[error("CLAWBAN_TOKEN_FILE is set but empty; refusing fallback to mcp.json.")]
    NoTokenFile,
    #[error(
        "Scoped token file missing, non-regular, or unreadable ({0}); refusing fallback to mcp.json."
    )]
    BadTokenFile(PathBuf),
    #[error("Scoped token file is empty ({0}); refusing fallback to mcp.json.")]
    EmptyTokenFile(PathBuf),
}

/// How to reach a running app.
#[derive(Clone, PartialEq, Eq)]
pub struct Address {
    pub port: u16,
    pub token: String,
}

/// What the file says about the app.
#[derive(Clone, PartialEq, Eq)]
pub enum App {
    At(Address),
    /// It doesn't run.
    Gone {
        /// It is the shipped app, which may be launched.
        may_launch: bool,
    },
}

/// Finds the app, again at each try: a restart changes both port and token.
#[derive(Clone, Debug)]
pub struct Finder {
    build: Build,
    file: PathBuf,
    /// The file is where this build's app has it, not one the environment names.
    is_own: bool,
    token_file: Option<PathBuf>,
}

fn given(path: Option<&PathBuf>) -> Option<PathBuf> {
    path.filter(|p| !p.as_os_str().is_empty()).cloned()
}

/// The shipped app's folder or anything in it, however the case is written.
fn is_shipped(path: &Path) -> bool {
    let names = path.components().map(|c| c.as_os_str().to_string_lossy());
    let names: Vec<String> = names.map(|name| name.to_lowercase()).collect();
    names
        .windows(2)
        .any(|two| two == ["application support", "clawban"])
}

/// Where `path` leads, through at most `links` links that lead to nothing yet. `canonicalize` gives up on those, though
/// the file may be there a moment later.
fn resolved(path: &Path, links: u8) -> PathBuf {
    for existing in path.ancestors() {
        let rest = path.strip_prefix(existing).unwrap_or(Path::new(""));
        if let Ok(real) = existing.canonicalize() {
            return real.join(rest);
        }
        if let Ok(to) = existing.read_link()
            && links > 0
        {
            let folder = existing.parent().unwrap_or(Path::new(""));
            // Without the slash that joining nothing leaves, which would follow the next link instead of reading it.
            let next: PathBuf = folder.join(to).join(rest).components().collect();
            return resolved(&next, links - 1);
        }
    }
    path.to_owned()
}

/// A token file is a plain file: a link, a pipe or something large isn't one Clawban made.
fn read_token(path: &Path) -> Option<String> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = rustix::fs::open(path, flags, Mode::empty()).ok()?;
    let about = rustix::fs::fstat(&file).ok()?;
    let size = u64::try_from(about.st_size).ok()?;
    let is_plain = FileType::from_raw_mode(about.st_mode) == FileType::RegularFile;
    if !is_plain || size == 0 || size > MOST_TOKEN {
        return None;
    }
    let mut text = String::new();
    let mut file = std::fs::File::from(file).take(MOST_TOKEN);
    file.read_to_string(&mut text).ok()?;
    Some(text.trim().to_owned())
}

impl Finder {
    pub fn new(build: Build, env: &Env) -> Result<Self, ConfigError> {
        let in_root = |root: PathBuf| root.join("mcp.json");
        let named = given(env.config.as_ref()).or_else(|| given(env.root.as_ref()).map(in_root));
        let is_own = named.is_none();
        let file = named
            .or_else(|| {
                let support = env.home.as_ref()?.join("Library/Application Support");
                Some(in_root(support.join(build.folder())))
            })
            .ok_or(ConfigError::NoHome)?;
        Ok(Self {
            build,
            file,
            is_own,
            token_file: env.token_file.clone(),
        })
    }

    /// The caller has a token of its own, and never gets to use another.
    pub const fn is_scoped(&self) -> bool {
        self.token_file.is_some()
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    fn own_token(&self) -> Result<Option<String>, ConfigError> {
        let Some(path) = &self.token_file else {
            return Ok(None);
        };
        if path.to_string_lossy().trim().is_empty() {
            return Err(ConfigError::NoTokenFile);
        }
        match read_token(path) {
            None => Err(ConfigError::BadTokenFile(path.clone())),
            Some(token) if token.is_empty() => Err(ConfigError::EmptyTokenFile(path.clone())),
            Some(token) => Ok(Some(token)),
        }
    }

    pub fn find(&self) -> Result<App, ConfigError> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct File {
            port: Option<u16>,
            token: Option<String>,
            profile: Option<String>,
        }
        let Self { build, file, .. } = self;
        let is_theirs = |path: &Path| *build == Build::Dev && is_shipped(path);
        // Where a link leads counts too.
        if is_theirs(file) || is_theirs(&resolved(file, MOST_LINKS)) {
            return Err(ConfigError::Shipped(file.clone()));
        }
        let own = self.own_token()?;
        let bytes = std::fs::read(file).unwrap_or_default();
        let said: File = serde_json::from_slice(&bytes).unwrap_or_default();
        if *build == Build::Dev && said.port == Some(SHIPPED_PORT) {
            return Err(ConfigError::Shipped(file.clone()));
        }
        let token = own.or(said.token).filter(|t| !t.is_empty());
        let address = said.port.filter(|port| *port != 0).zip(token);
        Ok(match address {
            Some((port, token)) => App::At(Address { port, token }),
            None => App::Gone {
                may_launch: self.is_installed_apps(said.profile.as_deref()),
            },
        })
    }

    /// Whether the file is the installed app's. The Swift app takes its own away when it quits, so for the bridge that
    /// belongs to the installed app no file says the same.
    fn is_installed_apps(&self, profile: Option<&str>) -> bool {
        match profile {
            Some(profile) => profile == "release",
            None => self.build == Build::Release && self.is_own,
        }
    }

    /// Whether the app that isn't answering may be launched.
    pub fn may_launch(&self) -> bool {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct File {
            profile: Option<String>,
        }
        let bytes = std::fs::read(&self.file).unwrap_or_default();
        let said: File = serde_json::from_slice(&bytes).unwrap_or_default();
        self.is_installed_apps(said.profile.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Place {
        dir: tempfile::TempDir,
        env: Env,
    }

    fn place(config: &str) -> Place {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("mcp.json"), config).unwrap();
        let env = Env {
            root: Some(dir.path().to_owned()),
            ..Env::default()
        };
        Place { dir, env }
    }

    impl Place {
        fn find(&self) -> Result<App, ConfigError> {
            Finder::new(Build::Dev, &self.env)?.find()
        }

        fn token(&mut self, name: &str, text: &str) -> PathBuf {
            let path = self.dir.path().join(name);
            std::fs::write(&path, text).unwrap();
            self.env.token_file = Some(path.clone());
            path
        }
    }

    fn at(port: u16, token: &str) -> App {
        App::At(Address {
            port,
            token: token.to_owned(),
        })
    }

    impl std::fmt::Debug for App {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(match self {
                Self::At(_) => "At",
                Self::Gone { may_launch: true } => "Gone, may launch",
                Self::Gone { may_launch: false } => "Gone",
            })
        }
    }

    #[test]
    fn the_file_is_the_one_named_else_the_one_in_the_root_else_the_dev_builds() {
        let file = |env: &Env| Finder::new(Build::Dev, env).map(|f| f.file);
        let mut env = Env::default();
        assert_eq!(file(&env), Err(ConfigError::NoHome));
        env.home = Some("/home/me".into());
        let own = "/home/me/Library/Application Support/Clawban-RuneDev/mcp.json";
        assert_eq!(file(&env), Ok(own.into()));
        env.root = Some("/tmp/root".into());
        assert_eq!(file(&env), Ok("/tmp/root/mcp.json".into()));
        env.config = Some("/tmp/other.json".into());
        assert_eq!(file(&env), Ok("/tmp/other.json".into()));
        // Set to nothing is not set.
        (env.root, env.config) = (Some("".into()), Some("".into()));
        assert_eq!(file(&env), Ok(own.into()));
    }

    #[test]
    fn the_shipped_app_is_never_asked() {
        let home = tempfile::tempdir().unwrap();
        let shipped = home.path().join("Library/Application Support/Clawban");
        std::fs::create_dir_all(&shipped).unwrap();
        let file = shipped.join("mcp.json");
        std::fs::write(&file, r#"{"port":5,"token":"sample"}"#).unwrap();
        let link = home.path().join("link.json");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        for config in [file, link] {
            let env = Env {
                config: Some(config),
                ..Env::default()
            };
            let found = Finder::new(Build::Dev, &env).unwrap().find();
            assert!(matches!(found, Err(ConfigError::Shipped(_))), "{found:?}");
        }
        let found = place(r#"{"port":47821,"token":"sample"}"#).find();
        assert!(matches!(found, Err(ConfigError::Shipped(_))), "{found:?}");
    }

    #[test]
    fn the_installed_apps_own_bridge_reads_its_file_and_may_launch_it() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("Library/Application Support/Clawban");
        std::fs::create_dir_all(&folder).unwrap();
        let mut env = Env {
            home: Some(home.path().to_owned()),
            ..Env::default()
        };
        let finder = Finder::new(Build::Release, &env).unwrap();
        assert_eq!(finder.file(), folder.join("mcp.json"));
        // The Swift app takes the file away as it quits.
        assert_eq!(finder.find(), Ok(App::Gone { may_launch: true }));
        assert!(finder.may_launch());
        // As the Swift app writes it, which knows no profile.
        let swifts =
            r#"{"port":47821,"token":"sample","pid":1,"bundleID":"com.sidpremkumar.clawban"}"#;
        std::fs::write(finder.file(), swifts).unwrap();
        assert_eq!(finder.find(), Ok(at(47821, "sample")));
        assert!(finder.may_launch());

        // Told to look elsewhere, it launches nothing.
        env.root = Some(home.path().join("other"));
        let finder = Finder::new(Build::Release, &env).unwrap();
        assert_eq!(finder.find(), Ok(App::Gone { may_launch: false }));
        assert!(!finder.may_launch());
    }

    #[test]
    fn the_shipped_app_is_not_asked_through_a_link_before_its_file_is_there() {
        let home = tempfile::tempdir().unwrap();
        let support = home.path().join("Library/Application Support");
        std::fs::create_dir_all(&support).unwrap();
        let link = |name: &str, to: &Path| {
            let link = home.path().join(name);
            std::os::unix::fs::symlink(to, &link).unwrap();
            link
        };
        let file = link("file.json", &support.join("Clawban/mcp.json"));
        let folder = link("folder", Path::new("Library/Application Support/Clawban"));
        let twice = link("twice.json", &file);
        // First with no such folder, then with the folder and no file in it.
        for _ in 0..2 {
            for config in [&file, &twice, &folder.join("mcp.json")] {
                let env = Env {
                    config: Some(config.clone()),
                    ..Env::default()
                };
                let found = Finder::new(Build::Dev, &env).unwrap().find();
                assert!(matches!(found, Err(ConfigError::Shipped(_))), "{config:?}");
            }
            let _ = std::fs::create_dir(support.join("Clawban"));
        }

        // Links that lead elsewhere, or round in a circle, only find no app.
        let own = link("own.json", &support.join("Clawban-RuneDev/mcp.json"));
        let circle = link("circle.json", &home.path().join("circle.json"));
        for config in [own, circle] {
            let env = Env {
                config: Some(config),
                ..Env::default()
            };
            let found = Finder::new(Build::Dev, &env).unwrap().find();
            assert_eq!(found, Ok(App::Gone { may_launch: false }));
        }
    }

    #[test]
    fn a_file_without_a_server_says_whether_the_app_may_be_launched() {
        let gone = |may_launch| Ok(App::Gone { may_launch });
        assert_eq!(place(r#"{"port":5,"token":"t"}"#).find(), Ok(at(5, "t")));
        assert_eq!(place(r#"{"profile":"release"}"#).find(), gone(true));
        for file in [
            "",
            "{",
            "{}",
            r#"{"profile":"dev"}"#,
            r#"{"port":0,"token":"t"}"#,
            r#"{"port":70000,"token":"t"}"#,
            r#"{"port":5,"token":""}"#,
        ] {
            assert_eq!(place(file).find(), gone(false), "{file}");
        }
    }

    #[test]
    fn a_token_file_is_used_and_nothing_else_ever_is() {
        let mut place = place(r#"{"port":5,"token":"main"}"#);
        let file = place.token("own", " own-token\n");
        assert_eq!(place.find(), Ok(at(5, "own-token")));

        place.env.token_file = Some("".into());
        assert_eq!(place.find(), Err(ConfigError::NoTokenFile));
        place.env.token_file = Some("  ".into());
        assert_eq!(place.find(), Err(ConfigError::NoTokenFile));
        let blank = place.token("blank", " \n");
        assert_eq!(place.find(), Err(ConfigError::EmptyTokenFile(blank)));
        for (name, text) in [("empty", ""), ("large", &"a".repeat(4097))] {
            let bad = place.token(name, text);
            assert_eq!(place.find(), Err(ConfigError::BadTokenFile(bad)));
        }
        let link = place.dir.path().join("link");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        for bad in [
            link,
            place.dir.path().to_owned(),
            place.dir.path().join("none"),
        ] {
            place.env.token_file = Some(bad.clone());
            assert_eq!(place.find(), Err(ConfigError::BadTokenFile(bad)));
        }
    }
}
