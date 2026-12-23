//! App Store Connect iOS signing setup (replaces `scripts/ios-signing.py`).
//!
//! Exit codes: 0 ready, 1 error, 3 no App Store Connect app record yet.

use std::collections::BTreeSet;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use crate::asc::AscClient;
use crate::{sys, time_parse};

const BUNDLE_ID: &str = "com.sidpremkumar.clawban.ios";
const BUNDLE_NAME: &str = "Clawban iOS";
const PROFILE_NAME: &str = "Clawban iOS App Store";
const IDENTITY: &str = "Apple Distribution";
const RENEW_BEFORE_SECS: i64 = 14 * 86_400;

fn profiles_dir() -> Result<PathBuf, String> {
    let home = sys::env_var("HOME").ok_or_else(|| "ios-signing: HOME is not set".to_owned())?;
    Ok(PathBuf::from(home).join("Library/Developer/Xcode/UserData/Provisioning Profiles"))
}

fn plist_expiration_unix(profile: &plist::Dictionary) -> Option<i64> {
    let date = profile.get("ExpirationDate")?.as_date()?;
    let st: SystemTime = date.into();
    match st.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).ok(),
        Err(e) => i64::try_from(e.duration().as_secs()).ok().map(|s| -s),
    }
}

fn installed_profile_expiry(dir: &Path) -> Option<i64> {
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<i64> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("mobileprovision") {
            continue;
        }
        let Some(path_str) = path.to_str() else {
            continue;
        };
        let Ok(out) = sys::run_capture("security", &["cms", "-D", "-i", path_str], None, None)
        else {
            continue;
        };
        let Ok(val) = plist::Value::from_reader(Cursor::new(out.stdout)) else {
            continue;
        };
        let Some(dict) = val.as_dictionary() else {
            continue;
        };
        if dict.get("Name").and_then(plist::Value::as_string) == Some(PROFILE_NAME)
            && let Some(exp) = plist_expiration_unix(dict)
        {
            best = Some(best.map_or(exp, |prev| prev.max(exp)));
        }
    }
    best
}

fn local_cert_serials() -> Result<BTreeSet<String>, String> {
    let out = sys::run_capture(
        "security",
        &["find-certificate", "-a", "-c", IDENTITY, "-p"],
        None,
        None,
    )?;
    let pem = String::from_utf8_lossy(&out.stdout);
    let mut serials = BTreeSet::new();
    for block in pem.split("-----END CERTIFICATE-----") {
        if !block.contains("BEGIN CERTIFICATE") {
            continue;
        }
        let full = format!("{block}-----END CERTIFICATE-----\n");
        let x509 = sys::run_capture(
            "openssl",
            &["x509", "-noout", "-serial"],
            None,
            Some(full.as_bytes()),
        )?;
        let text = String::from_utf8_lossy(&x509.stdout);
        if let Some((_, serial)) = text.trim().split_once('=') {
            let normalized = serial.trim().to_ascii_uppercase();
            let trimmed = normalized.trim_start_matches('0').to_owned();
            serials.insert(trimmed);
        }
    }
    Ok(serials)
}

fn ensure_bundle_id(client: &AscClient) -> Result<String, String> {
    let resp = client.request(
        "GET",
        "bundleIds",
        &[("filter[identifier]", BUNDLE_ID)],
        None,
        "ios-signing",
    )?;
    if let Some(items) = resp.get("data").and_then(Value::as_array) {
        for b in items {
            if b.pointer("/attributes/identifier").and_then(Value::as_str) == Some(BUNDLE_ID)
                && let Some(id) = b.get("id").and_then(Value::as_str)
            {
                return Ok(id.to_owned());
            }
        }
    }
    println!("ios-signing: registering bundle ID {BUNDLE_ID}");
    let body = json!({
        "data": {
            "type": "bundleIds",
            "attributes": {
                "identifier": BUNDLE_ID,
                "name": BUNDLE_NAME,
                "platform": "IOS"
            }
        }
    });
    let created = client.request("POST", "bundleIds", &[], Some(&body), "ios-signing")?;
    created
        .pointer("/data/id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "ios-signing: created bundleId response missing data.id".to_owned())
}

fn distribution_cert_id(client: &AscClient) -> Result<String, String> {
    let serials = local_cert_serials()?;
    if serials.is_empty() {
        return Err(format!(
            "ios-signing: no \"{IDENTITY}\" certificate in the login keychain"
        ));
    }
    let certs = client.request(
        "GET",
        "certificates",
        &[
            ("filter[certificateType]", "DISTRIBUTION,IOS_DISTRIBUTION"),
            ("limit", "200"),
        ],
        None,
        "ios-signing",
    )?;
    if let Some(items) = certs.get("data").and_then(Value::as_array) {
        for cert in items {
            if let Some(serial) = cert
                .pointer("/attributes/serialNumber")
                .and_then(Value::as_str)
            {
                let normalized = serial.to_ascii_uppercase();
                let trimmed = normalized.trim_start_matches('0');
                if serials.contains(trimmed)
                    && let Some(id) = cert.get("id").and_then(Value::as_str)
                {
                    return Ok(id.to_owned());
                }
            }
        }
    }
    Err(format!(
        "ios-signing: none of the keychain's \"{IDENTITY}\" certificates is on the Apple Developer account"
    ))
}

fn ensure_profile(client: &AscClient, bundle_id: &str) -> Result<(), String> {
    let now = sys::now_unix_secs();
    let dir = profiles_dir()?;
    if let Some(exp) = installed_profile_expiry(&dir)
        && exp - now > RENEW_BEFORE_SECS
    {
        return Ok(());
    }

    let cert_id = distribution_cert_id(client)?;
    let existing = client.request(
        "GET",
        "profiles",
        &[("filter[name]", PROFILE_NAME)],
        None,
        "ios-signing",
    )?;
    let mut content: Option<String> = None;
    if let Some(items) = existing.get("data").and_then(Value::as_array) {
        for profile in items {
            let state = profile
                .pointer("/attributes/profileState")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let exp_str = profile
                .pointer("/attributes/expirationDate")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let expires = time_parse::parse_rfc3339(exp_str).unwrap_or(0);
            if state == "ACTIVE" && expires - now > RENEW_BEFORE_SECS && content.is_none() {
                content = profile
                    .pointer("/attributes/profileContent")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
            } else if let Some(id) = profile.get("id").and_then(Value::as_str) {
                let _ = client.request(
                    "DELETE",
                    &format!("profiles/{id}"),
                    &[],
                    None,
                    "ios-signing",
                )?;
            }
        }
    }

    let content_b64 = match content {
        Some(c) => c,
        None => {
            println!("ios-signing: creating profile \"{PROFILE_NAME}\"");
            let body = json!({
                "data": {
                    "type": "profiles",
                    "attributes": {
                        "name": PROFILE_NAME,
                        "profileType": "IOS_APP_STORE"
                    },
                    "relationships": {
                        "bundleId": {"data": {"type": "bundleIds", "id": bundle_id}},
                        "certificates": {"data": [{"type": "certificates", "id": cert_id}]}
                    }
                }
            });
            let created = client.request("POST", "profiles", &[], Some(&body), "ios-signing")?;
            created
                .pointer("/data/attributes/profileContent")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| "ios-signing: created profile missing profileContent".to_owned())?
        }
    };

    let raw = STANDARD
        .decode(content_b64.trim())
        .map_err(|e| format!("ios-signing: base64 decode profile: {e}"))?;
    let decoded = sys::run_capture("security", &["cms", "-D"], None, Some(&raw))?;
    if !decoded.status.success() {
        return Err(format!(
            "ios-signing: security cms -D failed: {}",
            String::from_utf8_lossy(&decoded.stderr).trim()
        ));
    }
    let val = plist::Value::from_reader(Cursor::new(decoded.stdout))
        .map_err(|e| format!("ios-signing: parse profile plist: {e}"))?;
    let uuid = val
        .as_dictionary()
        .and_then(|d| d.get("UUID"))
        .and_then(plist::Value::as_string)
        .ok_or_else(|| "ios-signing: profile plist missing UUID".to_owned())?;

    fs::create_dir_all(&dir).map_err(|e| format!("ios-signing: mkdir {}: {e}", dir.display()))?;
    let dest = dir.join(format!("{uuid}.mobileprovision"));
    fs::write(&dest, &raw).map_err(|e| format!("ios-signing: write {}: {e}", dest.display()))?;
    println!("ios-signing: installed \"{PROFILE_NAME}\" ({uuid})");
    Ok(())
}

pub fn run(args: &[String]) -> Result<i32, String> {
    let signing_only = args.iter().any(|a| a == "--signing-only");
    let client = AscClient::from_env(Duration::from_secs(60))?;
    let bundle_id = ensure_bundle_id(&client)?;
    ensure_profile(&client, &bundle_id)?;
    if !signing_only {
        let apps = client.request(
            "GET",
            "apps",
            &[("filter[bundleId]", BUNDLE_ID)],
            None,
            "ios-signing",
        )?;
        let has_app = apps
            .get("data")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        if !has_app {
            eprintln!(
                "ios-signing: no App Store Connect app for {BUNDLE_ID} yet. Create it in App Store Connect \
                 (Apps → + → New App, pick this bundle ID), then re-run."
            );
            return Ok(3);
        }
    }
    Ok(0)
}
