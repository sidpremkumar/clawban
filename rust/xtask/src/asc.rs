//! Shared App Store Connect API client (ES256 JWT via `openssl` + `ureq`).

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use ureq::http;
use url::Url;

use crate::sys;

pub struct AscClient {
    key_id: String,
    issuer_id: String,
    key_path: String,
    timeout: Duration,
}

impl AscClient {
    pub fn from_env(timeout: Duration) -> Result<Self, String> {
        let key_id = sys::env_var("DONZO_ASC_KEY_ID")
            .ok_or_else(|| "missing env var DONZO_ASC_KEY_ID".to_owned())?;
        let issuer_id = sys::env_var("DONZO_ASC_ISSUER_ID")
            .ok_or_else(|| "missing env var DONZO_ASC_ISSUER_ID".to_owned())?;
        let key_path = sys::env_var("DONZO_ASC_KEY_PATH")
            .ok_or_else(|| "missing env var DONZO_ASC_KEY_PATH".to_owned())?;
        Ok(Self {
            key_id,
            issuer_id,
            key_path,
            timeout,
        })
    }

    fn token(&self) -> Result<String, String> {
        let now = sys::now_unix_secs();
        let header = json!({"alg": "ES256", "kid": self.key_id, "typ": "JWT"});
        let claims = json!({
            "iss": self.issuer_id,
            "iat": now,
            "exp": now + 300,
            "aud": "appstoreconnect-v1",
        });
        let head = URL_SAFE_NO_PAD.encode(header.to_string().as_bytes());
        let body = URL_SAFE_NO_PAD.encode(claims.to_string().as_bytes());
        let signing_input = format!("{head}.{body}");

        let out = sys::run_capture(
            "openssl",
            &["dgst", "-sha256", "-sign", &self.key_path],
            None,
            Some(signing_input.as_bytes()),
        )?;
        if !out.status.success() {
            return Err(format!(
                "openssl sign failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let raw_sig = der_ecdsa_to_p1363(&out.stdout)?;
        Ok(format!(
            "{signing_input}.{}",
            URL_SAFE_NO_PAD.encode(raw_sig)
        ))
    }

    pub fn request(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
        err_prefix: &str,
    ) -> Result<Value, String> {
        let mut url = Url::parse(&format!("https://api.appstoreconnect.apple.com/v1/{path}"))
            .map_err(|e| format!("{err_prefix}: invalid URL {path}: {e}"))?;
        if !query.is_empty() {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in query {
                pairs.append_pair(k, v);
            }
        }
        let jwt = self.token()?;
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(self.timeout))
            .build()
            .new_agent();

        let builder = http::Request::builder()
            .method(method)
            .uri(url.as_str())
            .header("Authorization", format!("Bearer {jwt}"))
            .header("Content-Type", "application/json");

        let mut resp = if let Some(val) = body {
            let payload = serde_json::to_vec(val)
                .map_err(|e| format!("{err_prefix}: serialize request body: {e}"))?;
            let req = builder
                .body(payload)
                .map_err(|e| format!("{err_prefix}: build request: {e}"))?;
            agent
                .run(req)
                .map_err(|e| format!("{err_prefix}: {method} {path} failed: {e}"))?
        } else {
            let req = builder
                .body(())
                .map_err(|e| format!("{err_prefix}: build request: {e}"))?;
            agent
                .run(req)
                .map_err(|e| format!("{err_prefix}: {method} {path} failed: {e}"))?
        };

        let status = resp.status().as_u16();
        let raw = resp
            .body_mut()
            .read_to_vec()
            .map_err(|e| format!("{err_prefix}: read response for {method} {path}: {e}"))?;
        if !(200..300).contains(&status) {
            let detail = String::from_utf8_lossy(&raw);
            return Err(format!(
                "{err_prefix}: {method} {path} failed ({status}): {detail}"
            ));
        }
        if raw.is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_slice(&raw)
            .map_err(|e| format!("{err_prefix}: parse JSON from {method} {path}: {e}"))
    }
}

/// Convert DER-encoded `SEQUENCE { INTEGER r, INTEGER s }` into the 64-byte `(r || s)` pair JWT expects.
fn der_ecdsa_to_p1363(der: &[u8]) -> Result<[u8; 64], String> {
    if der.len() < 8 || der[0] != 0x30 || der[2] != 0x02 {
        return Err("unexpected DER ECDSA signature header".to_owned());
    }
    let r_len = usize::from(der[3]);
    let r_start = 4;
    let r_end = r_start + r_len;
    if der.len() < r_end + 2 || der[r_end] != 0x02 {
        return Err("unexpected DER ECDSA signature layout for s".to_owned());
    }
    let s_len = usize::from(der[r_end + 1]);
    let s_start = r_end + 2;
    let s_end = s_start + s_len;
    if der.len() < s_end {
        return Err("truncated DER ECDSA signature".to_owned());
    }
    let mut out = [0u8; 64];
    copy_padded_32(&der[r_start..r_end], &mut out[..32])?;
    copy_padded_32(&der[s_start..s_end], &mut out[32..])?;
    Ok(out)
}

fn copy_padded_32(src: &[u8], dst: &mut [u8]) -> Result<(), String> {
    let trimmed = match src.iter().position(|&b| b != 0) {
        Some(pos) => &src[pos..],
        None => &[],
    };
    if trimmed.len() > 32 {
        return Err(format!("ECDSA integer too large: {} bytes", trimmed.len()));
    }
    let offset = 32 - trimmed.len();
    dst[offset..].copy_from_slice(trimmed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_der_ecdsa_with_leading_zero_padding() {
        // r = 33 bytes (leading 0x00 + 0x80..), s = 31 bytes
        let mut der = vec![0x30, 68, 0x02, 33, 0x00];
        der.extend_from_slice(&[0xAB; 32]);
        der.extend_from_slice(&[0x02, 31]);
        der.extend_from_slice(&[0xCD; 31]);

        let raw = der_ecdsa_to_p1363(&der).expect("valid DER");
        assert_eq!(&raw[..32], &[0xAB; 32]);
        assert_eq!(raw[32], 0x00);
        assert_eq!(&raw[33..], &[0xCD; 31]);
    }
}
