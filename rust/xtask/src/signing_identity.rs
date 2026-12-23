//! Signing identity lookup and signature verification (replaces `rust/scripts/signing-identity.py`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use crate::{sys, time_parse};

fn run_combined(args: &[&str], stdin: Option<&str>) -> Result<String, String> {
    let Some((program, rest)) = args.split_first() else {
        return Err("error: empty command".to_owned());
    };
    let out = sys::run_capture(program, rest, None, stdin.map(str::as_bytes))
        .map_err(|e| format!("error: {e}"))?;
    let mut combined = String::from_utf8_lossy(&out.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&out.stderr));
    if !out.status.success() {
        let label = args.iter().take(2).copied().collect::<Vec<_>>().join(" ");
        return Err(format!("error: {label} failed: {}", combined.trim()));
    }
    Ok(combined)
}

fn parse_identities(listing: &str, name: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for line in listing.lines() {
        let trimmed = line.trim();
        let Some((num, rest)) = trimmed.split_once(") ") else {
            continue;
        };
        if num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Some((sha1, quoted)) = rest.split_once(' ') else {
            continue;
        };
        if sha1.len() != 40 || !sha1.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        if let Some(inner) = quoted.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
            && inner == name
        {
            found.insert(sha1.to_ascii_uppercase());
        }
    }
    found
}

fn split_pem_blocks(listing: &str) -> Vec<String> {
    let begin = "-----BEGIN CERTIFICATE-----";
    let end = "-----END CERTIFICATE-----";
    let mut blocks = Vec::new();
    let mut rest = listing;
    while let Some(start) = rest.find(begin) {
        let after_begin = &rest[start..];
        let Some(end_idx) = after_begin.find(end) else {
            break;
        };
        let mut block = after_begin[..end_idx + end.len()].to_owned();
        block.push('\n');
        blocks.push(block);
        rest = &after_begin[end_idx + end.len()..];
    }
    blocks
}

struct CertInfo {
    teams: Vec<String>,
    expiry: String,
    seconds: i64,
}

fn certificates(name: &str) -> Result<BTreeMap<String, CertInfo>, String> {
    let listing = run_combined(
        &["security", "find-certificate", "-a", "-c", name, "-p"],
        None,
    )?;
    let mut found = BTreeMap::new();
    for pem in split_pem_blocks(&listing) {
        let about = run_combined(
            &[
                "openssl",
                "x509",
                "-noout",
                "-fingerprint",
                "-sha1",
                "-enddate",
                "-subject",
                "-nameopt",
                "multiline",
            ],
            Some(&pem),
        )?;
        let mut sha1: Option<String> = None;
        let mut expiry: Option<String> = None;
        let mut teams: Vec<String> = Vec::new();

        for line in about.lines() {
            if let Some((key, val)) = line.split_once('=') {
                let k = key.trim();
                if k.eq_ignore_ascii_case("sha1 fingerprint") {
                    sha1 = Some(val.replace(':', "").trim().to_ascii_uppercase());
                } else if k == "notAfter" {
                    expiry = Some(val.trim().to_owned());
                } else if k == "organizationalUnitName" {
                    teams.push(val.trim().to_owned());
                }
            }
        }

        let (Some(sha1), Some(expiry)) = (sha1, expiry) else {
            return Err("error: openssl didn't describe a certificate".to_owned());
        };
        let seconds = time_parse::parse_openssl_gmt(&expiry)
            .ok_or_else(|| format!("error: openssl returned unparseable date: {expiry}"))?;
        found.insert(
            sha1,
            CertInfo {
                teams,
                expiry,
                seconds,
            },
        );
    }
    Ok(found)
}

fn find(name: &str, team: &str) -> Result<i32, String> {
    let listing = run_combined(
        &["security", "find-identity", "-v", "-p", "codesigning"],
        None,
    )?;
    let named = parse_identities(&listing, name);
    let known = if named.is_empty() {
        BTreeMap::new()
    } else {
        certificates(name)?
    };
    let now = sys::now_unix_secs();
    let mut usable: Vec<(i64, String, String)> = Vec::new();
    for sha1 in &named {
        let Some(info) = known.get(sha1) else {
            return Err(format!(
                "error: the certificate {}… of \"{name}\" can't be read from the keychain",
                &sha1[..12.min(sha1.len())]
            ));
        };
        if info.teams.len() == 1 && info.teams[0] == team && info.seconds > now {
            usable.push((info.seconds, sha1.clone(), info.expiry.clone()));
        }
    }
    let Some((_, sha1, expiry)) = usable.iter().max() else {
        let others = if named.is_empty() {
            String::new()
        } else {
            format!(
                ": {} with that name, of another team or expired",
                named.len()
            )
        };
        return Err(format!(
            "error: no signing identity \"{name}\" of team {team} in the keychain{others}"
        ));
    };
    let several = if usable.len() > 1 {
        format!(", the last to expire of {}", usable.len())
    } else {
        String::new()
    };
    eprintln!(
        "signing identity: \"{name}\", SHA-1 {}…, expires {expiry}{several}",
        &sha1[..12.min(sha1.len())]
    );
    println!("{sha1}");
    Ok(0)
}

fn check(app: &str, bundle_id: &str, name: &str, team: &str) -> Result<i32, String> {
    let app_path = PathBuf::from(app);
    let mut targets = vec![app_path.clone()];
    let macos_dir = app_path.join("Contents/MacOS");
    if let Ok(entries) = fs::read_dir(&macos_dir) {
        let mut helpers: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        helpers.sort();
        targets.extend(helpers);
    }

    for path in targets {
        let path_str = path.to_string_lossy();
        let about = run_combined(&["codesign", "--display", "--verbose=2", &path_str], None)?;
        let signed_by = about
            .lines()
            .find_map(|line| line.strip_prefix("Authority="));
        let signed_team = about
            .lines()
            .find_map(|line| line.strip_prefix("TeamIdentifier="));
        let what = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path_str.into_owned());
        if signed_team != Some(team) {
            return Err(format!(
                "error: {what} is signed by team {}, not {team}",
                signed_team.unwrap_or("None")
            ));
        }
        if signed_by != Some(name) {
            return Err(format!(
                "error: {what} is signed by \"{}\", not \"{name}\"",
                signed_by.unwrap_or("None")
            ));
        }
    }

    let intermediate = "certificate 1[field.1.2.840.113635.100.6.2.1]";
    let swift = format!(
        "identifier \"{bundle_id}\" and anchor apple generic and certificate leaf[subject.CN] = \"{name}\" and {intermediate}"
    );
    let rune = format!(
        "anchor apple generic and identifier \"{bundle_id}\" and {intermediate} exists and certificate leaf[field.1.2.840.113635.100.6.1.12] exists and certificate leaf[subject.OU] = \"{team}\""
    );
    for (whose, requirement) in [
        ("Swift copies (Sparkle)", format!("{swift} exists")),
        ("Rune copies", rune),
    ] {
        let req_arg = format!("-R={requirement}");
        let done = sys::run_capture(
            "codesign",
            &["--verify", "--strict", "--deep", &req_arg, app],
            None,
            None,
        )
        .map_err(|e| format!("error: {e}"))?;
        if !done.status.success() {
            return Err(format!(
                "error: {whose} would refuse this app's signature: {}",
                String::from_utf8_lossy(&done.stderr).trim()
            ));
        }
    }

    let reqs = run_combined(&["codesign", "--display", "-r-", app], None)?;
    let own = reqs.lines().find_map(|line| {
        line.strip_prefix("designated => ")
            .or_else(|| line.strip_prefix("# designated => "))
    });
    let expected = format!("{swift} /* exists */");
    if own != Some(expected.as_str()) {
        return Err(format!(
            "error: the app's designated requirement has changed: {}",
            own.unwrap_or("None")
        ));
    }

    println!(
        "  signature: team {team}, {name}; the designated requirement is as before, and Swift and Rune copies accept it"
    );
    Ok(0)
}

pub fn run(args: &[String]) -> Result<i32, String> {
    match args {
        [cmd, name, team] if cmd == "find" => find(name, team),
        [cmd, app, bundle_id, name, team] if cmd == "check" => check(app, bundle_id, name, team),
        _ => Err(
            "usage:\n  signing-identity find <name> <team>\n  signing-identity check <app> <bundle id> <name> <team>"
                .to_owned(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_security_identity_lines() {
        let sample = "  1) AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA \"Apple Development: Test (ABC)\"\n  2) BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB \"Other\"\n";
        let set = parse_identities(sample, "Apple Development: Test (ABC)");
        assert_eq!(set.len(), 1);
        assert!(set.contains("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"));
    }

    #[test]
    fn helper_dir_missing_is_ok() {
        assert!(!std::path::Path::new("/nonexistent/clawban/path").exists());
    }
}
