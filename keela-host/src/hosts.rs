//! The hosts that a program may connect to, and the one way in which each of them is written.

use std::fmt;

use ureq::http::Uri;
use ureq::http::uri::Scheme;

const ENCRYPTED_PORT: u16 = 443;
const PLAIN_PORT: u16 = 80;

/// Somebody who answers requests. Another port, or no encryption, makes it somebody else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Site {
    is_encrypted: bool,
    /// In small letters.
    host: String,
    port: u16,
}

/// What an `allow` says about hosts.
#[derive(Debug, Clone, Default)]
pub(crate) struct Hosts {
    /// Whoever answers there has to prove who it is.
    known: Vec<Site>,
    /// Nobody proves anything, because the program says so.
    unverified: Vec<Site>,
}

impl Site {
    /// What an address leads to, unless it is one that cannot be used.
    pub fn of(address: &Uri) -> Option<Self> {
        let scheme = address.scheme()?;
        let is_encrypted = *scheme == Scheme::HTTPS;

        if !is_encrypted && *scheme != Scheme::HTTP {
            return None;
        }

        let authority = address.authority()?;

        // A name and a password would stand in the address, where they end up in logs.
        if authority.as_str().contains('@') || authority.host().is_empty() {
            return None;
        }

        // A port that is no number is not the usual one.
        let port = match authority.as_str().strip_prefix(authority.host()) {
            Some("") => {
                if is_encrypted {
                    ENCRYPTED_PORT
                } else {
                    PLAIN_PORT
                }
            }

            Some(_) => authority.port_u16()?,
            None => return None,
        };

        Some(Self { is_encrypted, host: authority.host().to_ascii_lowercase(), port })
    }

    /// One that stands in an `allow`, which has no `https://` because that is what is meant.
    fn written(text: &str) -> Option<Self> {
        let whole = if text.contains("://") { text.to_owned() } else { format!("https://{text}") };

        Self::of(&whole.parse().ok()?)
    }
}

impl fmt::Display for Site {
    /// As it stands in an `allow`.
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { is_encrypted, host, port } = self;
        let usual = if *is_encrypted { ENCRYPTED_PORT } else { PLAIN_PORT };

        out.write_str(if *is_encrypted { "" } else { "http://" })?;
        out.write_str(host)?;

        if *port == usual { Ok(()) } else { write!(out, ":{port}") }
    }
}

impl Hosts {
    pub fn new(known: &[String], unverified: &[String]) -> Self {
        let sites = |all: &[String]| all.iter().filter_map(|text| Site::written(text)).collect();

        Self { known: sites(known), unverified: sites(unverified) }
    }

    pub fn allow(&self, site: &Site) -> bool {
        self.known.contains(site) || self.unverified.contains(site)
    }

    /// Whether a site has to prove who it is. One that stands in both lists has to.
    pub fn verify(&self, site: &Site) -> bool {
        self.known.contains(site) || !self.unverified.contains(site)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(address: &str) -> Option<String> {
        address.parse().ok().and_then(|address| Site::of(&address)).map(|site| site.to_string())
    }

    #[test]
    fn an_address_leads_to_one_site() {
        let tries = [
            ("https://api.example.com/a?b", Some("api.example.com")),
            ("HTTPS://API.Example.com:443", Some("api.example.com")),
            ("https://api.example.com:8443/", Some("api.example.com:8443")),
            ("http://localhost:3000", Some("http://localhost:3000")),
            ("http://localhost:443", Some("http://localhost:443")),
            ("https://[::1]:8080/", Some("[::1]:8080")),
            ("https://api.example.com.", Some("api.example.com.")),
            ("https://name:secret@api.example.com", None),
            ("https://api.example.com@evil.example", None),
            ("https://api.example.com:/", None),
            ("https://api.example.com:99999/", None),
            ("ftp://api.example.com", None),
            ("file:///etc/passwd", None),
            ("/only/a/path", None),
            ("api.example.com", None),
        ];

        for (address, wanted) in tries {
            assert_eq!(site(address).as_deref(), wanted, "{address}");
        }
    }

    #[test]
    fn only_what_is_written_is_allowed() {
        let hosts = Hosts::new(
            &["api.example.com".to_owned(), "both.example".to_owned()],
            &["nas.local:5001".to_owned(), "both.example".to_owned()],
        );

        let ask = |address: &str| {
            let site = Site::of(&address.parse().unwrap()).unwrap();

            (hosts.allow(&site), hosts.verify(&site))
        };

        assert_eq!(ask("https://api.example.com/x"), (true, true));
        assert_eq!(ask("https://nas.local:5001/x"), (true, false));
        assert_eq!(ask("https://both.example/x"), (true, true));

        for address in [
            "http://api.example.com/",
            "https://api.example.com:444/",
            "https://api.example.com./",
            "https://v2.api.example.com/",
            "https://nas.local/",
        ] {
            assert_eq!(ask(address), (false, true), "{address}");
        }
    }
}
