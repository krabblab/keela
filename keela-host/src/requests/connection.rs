//! The way to a host: looking it up, and the proxy in between.

use std::env;

use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;
use ureq::unversioned::transport::time::Duration;
use ureq::{Proxy, ProxyProtocol};

/// Where a computer says which proxy it uses. The first that is set counts.
const PROXIES: [&str; 6] =
    ["ALL_PROXY", "all_proxy", "HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"];

const EXCEPTIONS: [&str; 2] = ["NO_PROXY", "no_proxy"];

/// The proxy that a request goes through.
pub(super) struct Through {
    pub proxy: Proxy,
    /// The variable that has it. What is in there can hold a password.
    pub name: &'static str,
    pub is_encrypted: bool,
}

/// The proxy that this computer is set up with. The library would go around one that it cannot use, and
/// then a host sees who asks.
pub(super) fn proxy_for(address: &Uri, verify: bool) -> Result<Option<Through>, String> {
    let Some(name) = first_set(&PROXIES) else {
        return Ok(None);
    };

    if is_exception(address) {
        return Ok(None);
    }

    let Some(proxy) = env::var(name).ok().and_then(|value| Proxy::new(&value).ok()) else {
        return Err(format!("`{name}` in the environment is no address of a proxy"));
    };

    let is_encrypted = match proxy.protocol() {
        ProxyProtocol::Http => false,

        // The library would leave out the check of the proxy too, which can get a password.
        ProxyProtocol::Https if !verify => {
            return Err(format!(
                "it is in `connect_unverified`, which does not work through the encrypted proxy in `{name}`. `NO_PROXY` can name this host"
            ));
        }

        ProxyProtocol::Https => true,

        _ => {
            return Err(format!(
                "`{name}` in the environment is a kind of proxy that Keela cannot use. It can use `http://` and `https://`"
            ));
        }
    };

    Ok(Some(Through { proxy, name, is_encrypted }))
}

fn first_set(names: &[&'static str]) -> Option<&'static str> {
    let is_set = |name: &&str| env::var_os(name).is_some_and(|value| !value.is_empty());

    names.iter().copied().find(is_set)
}

/// Whether a host is asked without the proxy.
fn is_exception(address: &Uri) -> bool {
    let Some(listed) = first_set(&EXCEPTIONS).and_then(|name| env::var(name).ok()) else {
        return false;
    };

    // The library compares the hosts, and wants a proxy for that. It takes a space for a part of a host.
    let proxy = Proxy::builder(ProxyProtocol::Http).host("localhost");

    listed
        .split(',')
        .map(str::trim)
        .filter(|host| !host.is_empty())
        .fold(proxy, |proxy, host| proxy.no_proxy(host))
        .build()
        .is_ok_and(|proxy| proxy.is_no_proxy(address))
}

/// Looks up hosts, and says so when there is none. The library calls that an error of the system.
#[derive(Debug)]
pub(super) struct Lookup(pub DefaultResolver);

impl Resolver for Lookup {
    fn resolve(
        &self,
        address: &Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        // With a limit, the library starts one more thread for each lookup and leaves it behind. This
        // thread can wait itself, because the program does not wait for it.
        let timeout = NextTimeout { after: Duration::NotHappening, ..timeout };

        self.0.resolve(address, config, timeout).map_err(|error| match error {
            ureq::Error::Io(_) => ureq::Error::HostNotFound,
            error => error,
        })
    }
}
