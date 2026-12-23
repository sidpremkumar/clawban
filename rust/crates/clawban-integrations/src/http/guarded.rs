//! Downloads from addresses other people chose: a picture in a pull request, an icon an agent asked for.
//!
//! Such an address must not reach this machine or its network. The host is looked up once, every address it has must
//! be public, and the connection goes to exactly those addresses, with the original host as the TLS server name. A
//! second lookup, which could answer differently (DNS rebinding), never happens. A redirect is a new address: it is
//! checked the same way, and only followed when the caller allows it.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use ureq::Agent;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::tls::RootCerts;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use url::{Host, Url};

use super::HttpError;
use super::ureq_client::{config, explain, read};

const HTTPS_PORT: u16 = 443;

/// Why a download was refused or failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GuardError {
    #[error("The address must start with https://.")]
    NotHttps,
    #[error("Addresses with a user name or password are not allowed.")]
    Credentials,
    #[error("Addresses must use port 443.")]
    Port,
    #[error("Refused an address that points to a private or reserved network ({0}).")]
    Private(IpAddr),
    #[error("Redirects are not allowed (HTTP {0}).")]
    Redirect(u16),
    #[error("The download failed (HTTP {0}).")]
    Status(u16),
    #[error("The server sent {0} instead.")]
    ContentType(String),
    #[error("The download failed: {0}.")]
    Http(#[from] HttpError),
}

/// Whether anyone on the internet could reach `ip`. Everything reserved is refused, and so is every form that carries
/// an IPv4 address inside an IPv6 one.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

const fn is_public_v4(ip: Ipv4Addr) -> bool {
    !matches!(
        ip.octets(),
        [0 | 10 | 127 | 224.., ..]          // this network, private, loopback, multicast and reserved
        | [100, 64..=127, ..]               // carrier NAT
        | [169, 254, ..]                    // link-local, cloud metadata
        | [172, 16..=31, ..]                // private
        | [192, 0, 0 | 2, _]                // protocol assignments, documentation
        | [192, 88, 99, _]                  // 6to4 relays
        | [192, 168, ..]                    // private
        | [198, 18 | 19, ..]                // benchmarks
        | [198, 51, 100, _]                 // documentation
        | [203, 0, 113, _] // documentation
    )
}

const fn is_public_v6(ip: Ipv6Addr) -> bool {
    !matches!(
        ip.segments(),
        [0, 0, 0, 0, 0, 0, ..]              // unspecified, loopback, IPv4-compatible
        | [0, 0, 0, 0, 0, 0xffff, ..]       // IPv4-mapped
        | [0, 0, 0, 0, 0xffff, 0, ..]       // IPv4-translated
        | [0x64, 0xff9b, ..]                // NAT64
        | [0x100, 0, 0, 0, ..]              // discard
        | [0x2001, 0..=0x1ff, ..]           // Teredo and other protocol assignments
        | [0x2001, 0xdb8, ..]               // documentation
        | [0x2002, ..]                      // 6to4
        | [0x3fff, 0..=0xfff, ..]           // documentation
        | [0x5f00, ..]                      // segment routing
        | [0xfc00..=0xfdff, ..]             // unique local
        | [0xfe80..=0xfeff, ..]             // link-local, site-local
        | [0xff00..=0xffff, ..] // multicast
    )
}

/// `raw` as an address this module may request: https on port 443, without credentials, and not a private IP address.
pub fn guarded_url(raw: &str) -> Result<Url, GuardError> {
    let url = Url::parse(raw.trim()).map_err(|_| GuardError::NotHttps)?;
    check(&url)?;
    Ok(url)
}

fn check(url: &Url) -> Result<(), GuardError> {
    if url.scheme() != "https" {
        return Err(GuardError::NotHttps);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(GuardError::Credentials);
    }
    // `port` is `None` for the scheme's own, 443.
    if url.port().is_some() {
        return Err(GuardError::Port);
    }
    match url.host() {
        Some(Host::Ipv4(ip)) => refuse_private(ip.into()),
        Some(Host::Ipv6(ip)) => refuse_private(ip.into()),
        Some(Host::Domain(_)) => Ok(()),
        None => Err(GuardError::NotHttps),
    }
}

fn refuse_private(ip: IpAddr) -> Result<(), GuardError> {
    if is_public(ip) {
        Ok(())
    } else {
        Err(GuardError::Private(ip))
    }
}

type Route = Box<dyn Fn(SocketAddr) -> SocketAddr + Send + Sync>;

/// Looks a host up once and lets the connection have the addresses only if all of them are public.
struct PublicOnly<R> {
    inner: R,
    /// Where to connect for a checked address: itself, except in tests.
    route: Route,
}

impl<R> fmt::Debug for PublicOnly<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PublicOnly")
    }
}

impl<R: Resolver> Resolver for PublicOnly<R> {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut found = self.inner.resolve(uri, config, timeout)?;
        for address in found.iter() {
            refuse_private(address.ip()).map_err(|refused| ureq::Error::Other(refused.into()))?;
        }
        for address in found.iter_mut() {
            address.set_port(HTTPS_PORT);
            *address = (self.route)(*address);
        }
        Ok(found)
    }
}

/// What a download may be.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_bytes: u64,
    /// For each request; a redirect starts another.
    pub timeout: Duration,
    pub max_redirects: u32,
    /// The start of the content types to accept, like `image/`. An answer that doesn't say, or says only that it is
    /// bytes, passes: check the bytes.
    pub content_type: &'static str,
}

/// Downloads over https from public addresses only.
#[derive(Debug)]
pub struct GuardedClient {
    agent: Agent,
}

impl Default for GuardedClient {
    fn default() -> Self {
        Self::new()
    }
}

impl GuardedClient {
    /// A client that verifies certificates the way macOS does.
    pub fn new() -> Self {
        Self::with(
            DefaultResolver::default(),
            Box::new(|address| address),
            RootCerts::PlatformVerifier,
        )
    }

    fn with(inner: impl Resolver, route: Route, roots: RootCerts) -> Self {
        let config = config(roots)
            .https_only(true)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .max_idle_connections(0)
            .build();
        Self {
            agent: Agent::with_parts(
                config,
                DefaultConnector::default(),
                PublicOnly { inner, route },
            ),
        }
    }

    /// The bytes at `raw`.
    pub fn get(&self, raw: &str, limits: &Limits) -> Result<Vec<u8>, GuardError> {
        let mut url = guarded_url(raw)?;
        for redirects_left in (0..=limits.max_redirects).rev() {
            let answer = self
                .agent
                .get(url.as_str())
                .header("Accept", format!("{}*", limits.content_type))
                .config()
                .timeout_global(Some(limits.timeout))
                .build()
                .call()
                .map_err(refused_or_failed)?;
            let status = answer.status().as_u16();
            match status {
                200..=299 => {}
                300..=399 if redirects_left > 0 => {
                    let to = answer.headers().get("location");
                    let to = to
                        .and_then(|to| url.join(to.to_str().ok()?).ok())
                        .ok_or(GuardError::Status(status))?;
                    check(&to)?;
                    url = to;
                    continue;
                }
                300..=399 => return Err(GuardError::Redirect(status)),
                _ => return Err(GuardError::Status(status)),
            }
            let answer = read(answer, limits.max_bytes)?;
            let kind = answer
                .header("content-type")
                .unwrap_or_default()
                .to_lowercase();
            let bytes = kind.is_empty() || kind.contains("octet-stream");
            if !bytes && !kind.starts_with(limits.content_type) {
                return Err(GuardError::ContentType(kind.chars().take(60).collect()));
            }
            return Ok(answer.body);
        }
        Err(HttpError::TooManyRedirects.into())
    }
}

fn refused_or_failed(error: ureq::Error) -> GuardError {
    if let ureq::Error::Other(inner) = &error
        && let Some(refused) = inner.downcast_ref::<GuardError>()
    {
        return refused.clone();
    }
    explain(error).into()
}

#[cfg(test)]
#[path = "guarded_tests.rs"]
mod tests;
