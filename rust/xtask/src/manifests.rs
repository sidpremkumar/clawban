//! Release manifest checks, simulator lookup, and update-lab helpers
//! (replaces inline Python in `publish-update.sh`, `promote-release.sh`, `ios-shots.sh`, `update-lab.sh`).

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::thread;

use serde::Deserialize;
use serde_json::Value;

use crate::sys;

#[derive(Deserialize)]
struct ManifestSummary {
    channel: String,
    sequence: Value,
    release: ReleaseSummary,
}

#[derive(Deserialize)]
struct ReleaseSummary {
    version: String,
    targets: BTreeMap<String, TargetSummary>,
}

#[derive(Deserialize)]
struct TargetSummary {
    sha256: String,
    signature: Option<String>,
}

/// Replaces inline Python in `scripts/rune/publish-update.sh`.
pub fn run_manifest_check(args: &[String]) -> Result<i32, String> {
    let Some((expected_sha, paths)) = args.split_first() else {
        return Err("usage: manifest-check <sha256> <manifest.json>...".to_owned());
    };
    if paths.is_empty() {
        return Err("usage: manifest-check <sha256> <manifest.json>...".to_owned());
    }
    for path in paths {
        let raw = fs::read_to_string(path).map_err(|e| format!("error: read {path}: {e}"))?;
        let manifest: ManifestSummary =
            serde_json::from_str(&raw).map_err(|e| format!("error: parse {path}: {e}"))?;
        let Some(target) = manifest.release.targets.get("darwin-aarch64") else {
            return Err(format!("error: {path} has no darwin-aarch64 target"));
        };
        let has_sig = target.signature.as_deref().is_some_and(|s| !s.is_empty());
        if target.sha256 != *expected_sha || !has_sig {
            return Err(format!(
                "error: {path} has the wrong checksum, or no signature"
            ));
        }
        println!(
            "  {}.json: channel {}, version {}, sequence {}\n    sha256 {}",
            manifest.channel,
            manifest.channel,
            manifest.release.version,
            manifest.sequence,
            target.sha256
        );
    }
    Ok(0)
}

/// Replaces inline Python in `scripts/rune/promote-release.sh`.
pub fn run_manifest_promote(args: &[String]) -> Result<i32, String> {
    let [path, version] = args else {
        return Err("usage: manifest-promote <stable.json> <version>".to_owned());
    };
    let notes =
        sys::env_var("NOTES").ok_or_else(|| "error: NOTES env var is not set".to_owned())?;
    let raw = fs::read_to_string(path).map_err(|e| format!("error: read {path}: {e}"))?;
    let mut manifest: Value =
        serde_json::from_str(&raw).map_err(|e| format!("error: parse {path}: {e}"))?;

    let channel = manifest
        .get("channel")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let release_version = manifest
        .get("release")
        .and_then(|r| r.get("version"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if channel != "stable" || release_version != *version {
        return Err(format!(
            "error: stable.json is for {channel} {release_version}, not stable {version}"
        ));
    }

    let targets_signed = manifest
        .get("release")
        .and_then(|r| r.get("targets"))
        .and_then(Value::as_object)
        .is_some_and(|targets| {
            targets.values().all(|t| {
                t.get("signature")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty())
            })
        });
    if !targets_signed {
        return Err("error: stable.json isn't signed".to_owned());
    }

    let Some(release_obj) = manifest.get_mut("release").and_then(Value::as_object_mut) else {
        return Err("error: stable.json has no release object".to_owned());
    };
    release_obj.insert("notes".to_owned(), Value::String(notes));

    let mut formatted =
        serde_json::to_string_pretty(&manifest).map_err(|e| format!("error: serialize: {e}"))?;
    formatted.push('\n');
    fs::write(path, formatted).map_err(|e| format!("error: write {path}: {e}"))?;
    Ok(0)
}

/// Replaces inline Python in `rust/scripts/update-lab.sh` (flip 1 bit at byte offset 1_000_000).
pub fn run_lab_tamper(args: &[String]) -> Result<i32, String> {
    let [path] = args else {
        return Err("usage: lab-tamper <file>".to_owned());
    };
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| format!("error: open {path}: {e}"))?;
    file.seek(SeekFrom::Start(1_000_000))
        .map_err(|e| format!("error: seek {path}: {e}"))?;
    let mut byte = [0u8; 1];
    file.read_exact(&mut byte)
        .map_err(|e| format!("error: read {path}: {e}"))?;
    byte[0] ^= 1;
    file.seek(SeekFrom::Start(1_000_000))
        .map_err(|e| format!("error: seek {path}: {e}"))?;
    file.write_all(&byte)
        .map_err(|e| format!("error: write {path}: {e}"))?;
    Ok(0)
}

fn resolve_under(root: &Path, req_path: &str) -> Option<PathBuf> {
    let clean = req_path.split(['?', '#']).next().unwrap_or(req_path);
    let mut rel = PathBuf::new();
    for comp in Path::new(clean).components() {
        match comp {
            Component::Normal(part) => rel.push(part),
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir | Component::Prefix(_) => return None,
        }
    }
    Some(root.join(rel))
}

fn serve_connection(mut stream: TcpStream, root: &Path) {
    let mut buf = [0u8; 8192];
    let Ok(n) = stream.read(&mut buf) else {
        return;
    };
    if n == 0 {
        return;
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let Some(first_line) = req.lines().next() else {
        return;
    };
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        let _ = stream.write_all(
            b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    let Some(path) = resolve_under(root, raw_target) else {
        let _ = stream.write_all(
            b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    };
    let Ok(mut file) = fs::File::open(&path) else {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let Ok(meta) = file.metadata() else {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    if !meta.is_file() {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let content_type = match path.extension().and_then(|s| s.to_str()) {
        Some("json") => "application/json",
        Some("xml") => "application/xml",
        Some("zip") => "application/zip",
        Some("html") => "text/html; charset=utf-8",
        _ => "application/octet-stream",
    };
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        meta.len()
    );
    if stream.write_all(header.as_bytes()).is_err() {
        return;
    }
    if method == "GET" {
        let _ = std::io::copy(&mut file, &mut stream);
    }
}

/// Replaces `python3 -m http.server` + port probe in `rust/scripts/update-lab.sh`.
/// Binds `127.0.0.1:0`, writes the chosen port to `<port-file>` atomically, and serves `<dir>`.
pub fn run_lab_serve(args: &[String]) -> Result<i32, String> {
    let [dir, port_file] = args else {
        return Err("usage: lab-serve <dir> <port-file>".to_owned());
    };
    let root = fs::canonicalize(dir).map_err(|e| format!("error: canonicalize {dir}: {e}"))?;
    let listener =
        TcpListener::bind("127.0.0.1:0").map_err(|e| format!("error: bind 127.0.0.1:0: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("error: local_addr: {e}"))?
        .port();

    let tmp_path = format!("{port_file}.tmp");
    fs::write(&tmp_path, format!("{port}\n"))
        .map_err(|e| format!("error: write {tmp_path}: {e}"))?;
    fs::rename(&tmp_path, port_file).map_err(|e| format!("error: rename {port_file}: {e}"))?;

    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        let root_clone = root.clone();
        thread::spawn(move || serve_connection(stream, &root_clone));
    }
    Ok(0)
}

#[derive(Deserialize)]
struct SimDevicesResponse {
    devices: BTreeMap<String, Vec<SimDevice>>,
}

#[derive(Deserialize)]
struct SimDevice {
    name: String,
    udid: String,
}

#[derive(Deserialize)]
struct SimRuntimesResponse {
    runtimes: Vec<SimRuntime>,
}

#[derive(Deserialize)]
struct SimRuntime {
    platform: Option<String>,
    identifier: String,
}

#[derive(Deserialize)]
struct SimDeviceTypesResponse {
    devicetypes: Vec<SimDeviceType>,
}

#[derive(Deserialize)]
struct SimDeviceType {
    identifier: String,
}

fn simctl(args: &[&str]) -> Result<String, String> {
    let mut full = vec!["simctl"];
    full.extend_from_slice(args);
    let out = sys::run_capture("xcrun", &full, None, None)?;
    if !out.status.success() {
        return Err(format!(
            "xcrun simctl {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn matches_ios_major_minor(id: &str) -> bool {
    let Some(idx) = id.rfind("iOS-") else {
        return false;
    };
    let tail = &id[idx + 4..];
    let Some((major, minor)) = tail.split_once('-') else {
        return false;
    };
    !major.is_empty()
        && !minor.is_empty()
        && major.bytes().all(|b| b.is_ascii_digit())
        && minor.bytes().all(|b| b.is_ascii_digit())
}

fn matches_iphone_pro(id: &str) -> bool {
    id.ends_with("iPhone-17-Pro") || id.ends_with("iPhone-18-Pro") || id.ends_with("iPhone-19-Pro")
}

/// Replaces inline Python in `scripts/ios-shots.sh`.
pub fn run_ios_sim(args: &[String]) -> Result<i32, String> {
    let [device] = args else {
        return Err("usage: ios-sim <duo|phone>".to_owned());
    };
    let name = format!("Clawban Shots ({device})");

    let devices_json = simctl(&["list", "devices", "available", "-j"])?;
    let devices_resp: SimDevicesResponse =
        serde_json::from_str(&devices_json).map_err(|e| format!("parse simctl devices: {e}"))?;
    for devs in devices_resp.devices.values() {
        for d in devs {
            if d.name == name {
                println!("{}", d.udid);
                return Ok(0);
            }
        }
    }

    let runtimes_json = simctl(&["list", "runtimes", "available", "-j"])?;
    let runtimes_resp: SimRuntimesResponse =
        serde_json::from_str(&runtimes_json).map_err(|e| format!("parse simctl runtimes: {e}"))?;
    let runtime = runtimes_resp
        .runtimes
        .iter()
        .filter(|r| r.platform.as_deref() == Some("iOS"))
        .rfind(|r| match device.as_str() {
            "duo" => r.identifier.ends_with("iPhone19-4"),
            "phone" => matches_ios_major_minor(&r.identifier),
            _ => false,
        })
        .ok_or_else(|| {
            let pattern = if device == "duo" {
                "iPhone19-4$"
            } else {
                "iOS-[0-9]+-[0-9]+$"
            };
            format!(
                "no iOS Simulator runtime matches {pattern}: run  xcodebuild -downloadPlatform iOS"
            )
        })?;

    let types_json = simctl(&["list", "devicetypes", "-j"])?;
    let types_resp: SimDeviceTypesResponse =
        serde_json::from_str(&types_json).map_err(|e| format!("parse simctl devicetypes: {e}"))?;
    let dev_type = types_resp
        .devicetypes
        .iter()
        .rfind(|t| match device.as_str() {
            "duo" => t.identifier.ends_with("iPhone-Duo"),
            "phone" => matches_iphone_pro(&t.identifier),
            _ => false,
        })
        .ok_or_else(|| {
            let pattern = if device == "duo" {
                "iPhone-Duo$"
            } else {
                "iPhone-1[7-9]-Pro$"
            };
            format!("no simulator device type matches {pattern}")
        })?;

    let created = simctl(&["create", &name, &dev_type.identifier, &runtime.identifier])?;
    println!("{}", created.trim());
    Ok(0)
}
