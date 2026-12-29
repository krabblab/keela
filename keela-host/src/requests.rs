//! Asking other machines over HTTP, within what a program may.

mod connection;
mod reach;

use std::io::{self, ErrorKind, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::Instant;

use rust_decimal::Decimal;
use rustls::CertificateError;
use ureq::config::AutoHeaderValue;
use ureq::http::header::{ACCEPT, ACCEPT_LANGUAGE, CONTENT_TYPE, LOCATION, USER_AGENT};
use ureq::http::{HeaderMap, HeaderName, HeaderValue, Method, Response, StatusCode, Uri};
use ureq::tls::TlsConfig;
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::DefaultConnector;
use ureq::{Agent, Body};
use wasmtime::Linker;

use self::connection::{Lookup, Through, proxy_for};
pub use self::reach::{Answer, Reach, Web};

use crate::amounts::{Amount, Measure};
use crate::collections::map;
use crate::commands::{LOOK, Pieces};
use crate::files::{Attempt, cause, finish};
use crate::hosts::{Hosts, Site};
use crate::memory::Charge;
use crate::operations::MODULE;
use crate::state::{Host, Outcome, REPLY, Ref, State, record, reserve, take, text, text_in, wrong};
use crate::stop::{Stop, Why};
use crate::value::Value;

/// How long a request may take when the program does not say.
const USUAL_LIMIT: Amount =
    Amount { of: Measure::Duration, value: Decimal::from_parts(60, 0, 0, false, 0) };

/// How much an answer may hold.
const MOST_BYTES: usize = 10_000_000;

const PIECE_BYTES: usize = 64 * 1024;

/// How many pieces wait at most until the program takes them.
const WAITING: usize = 4;

const MOST_REDIRECTS: usize = 10;

/// More than any host takes, and less than what the library can send at once.
const MOST_HEADERS: usize = 100;
const MOST_HEADER_BYTES: usize = 32_000;

/// How many requests can be open at once, with those that a program waits for no more.
const MOST_REQUESTS: usize = 100;

/// What a program can ask for. Others open a way through a machine, or show what was sent.
const METHODS: [Method; 7] = [
    Method::GET,
    Method::HEAD,
    Method::POST,
    Method::PUT,
    Method::PATCH,
    Method::DELETE,
    Method::OPTIONS,
];

/// Headers that say where a request goes, or where it ends. A program that writes them could reach
/// another host than the one it may.
const OURS: [&str; 10] = [
    "connection",
    "content-length",
    "expect",
    "host",
    "keep-alive",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Headers that another host may see after a redirect. Any other can hold a secret for the first.
const HARMLESS: [HeaderName; 4] = [ACCEPT, ACCEPT_LANGUAGE, CONTENT_TYPE, USER_AGENT];

struct Request {
    method: Method,
    address: Uri,
    site: Site,
    headers: HeaderMap,
    /// Nothing, when it is empty.
    body: String,
    /// The memory for the headers and the body, which a slow host can need for longer than the program.
    charges: Vec<Charge>,
}

/// A request that is open, for as long as this lives.
struct Open(Arc<AtomicUsize>);

impl Open {
    fn new(count: &Arc<AtomicUsize>) -> Option<Self> {
        let open = Self(count.clone());

        (count.fetch_add(1, Ordering::Relaxed) < MOST_REQUESTS).then_some(open)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// What arrives from the thread that waits for the network.
enum Event {
    /// Who answers after all redirects, and how the answer begins.
    Began(Site, StatusCode, HeaderMap),
    Piece(Vec<u8>),
    /// All of it is there, or this is why not.
    Ended(Result<(), String>),
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

pub(crate) fn add_to(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(
        MODULE,
        "http_get",
        |mut host: Host<'_>, address: Ref, headers: Ref, limit: Ref, place: Ref| {
            let limit = limit_in(&host, limit)?;
            let answer = ask(&mut host, Method::GET, address, None, headers, limit)?;

            give_body(&mut host, answer, place)
        },
    )?;

    linker.func_wrap(
        MODULE,
        "http_post",
        |mut host: Host<'_>, address: Ref, body: Ref, headers: Ref, limit: Ref, place: Ref| {
            let limit = limit_in(&host, limit)?;
            let answer = ask(&mut host, Method::POST, address, body, headers, limit)?;

            give_body(&mut host, answer, place)
        },
    )?;

    linker.func_wrap(
        MODULE,
        "http_send",
        |mut host: Host<'_>,
         method: Ref,
         address: Ref,
         body: Ref,
         headers: Ref,
         limit: Ref,
         place: Ref| {
            let method = text_in(&host, method)?;
            let limit = limit_in(&host, limit)?;

            let answer = match METHODS.iter().find(|known| *known.as_str() == *method.of) {
                Some(method) => ask(&mut host, method.clone(), address, body, headers, limit)?,

                // It is not shown, because it is an address with a secret when somebody mixed them up.
                None => Err(format!(
                    "the first value has to be a method, which is one of {}",
                    METHODS.map(|method| format!("`{method}`")).join(", ")
                )),
            };

            let answer = match answer {
                Ok((_, reply)) => Ok(reply.into_value(&mut host)?),
                Err(problem) => Err(problem),
            };

            finish(&mut host, answer, place)
        },
    )?;

    Ok(())
}

fn limit_in(host: &Host<'_>, limit: Ref) -> Outcome<Amount> {
    match take(host, limit)? {
        Value::None => Ok(USUAL_LIMIT),
        Value::Amount(limit) => Ok(limit.of),
        _ => Err(wrong("a time limit that is no duration")),
    }
}

/// Gives a program the body alone, which it only wants when all went well.
fn give_body(
    host: &mut Host<'_>,
    answer: Result<(Site, Reply), String>,
    place: Ref,
) -> Outcome<Ref> {
    let body = match answer {
        Ok((_, reply)) if reply.status.is_success() => Ok(Value::Text(text(host, reply.body)?)),

        Ok((site, Reply { status, .. })) => {
            let name = status.canonical_reason().map(|name| format!(" ({name})"));

            Err(format!(
                "`{site}` answered with status {}{}",
                status.as_str(),
                name.unwrap_or_default()
            ))
        }

        Err(problem) => Err(problem),
    };

    finish(host, body, place)
}

impl Reply {
    fn into_value(self, host: &mut Host<'_>) -> Outcome<Value> {
        let mut entries = Vec::new();

        for name in self.headers.keys() {
            let values: Vec<_> = self
                .headers
                .get_all(name)
                .iter()
                .map(|value| String::from_utf8_lossy(value.as_bytes()))
                .collect();

            let name = text(host, name.as_str())?;
            let value = text(host, values.join(", "))?;

            entries.push((name, Value::Text(value)));
        }

        // In the order of `Answer::fields` in keela-types.
        let fields = vec![
            Value::Int(self.status.as_u16().into()),
            map(host, entries)?,
            Value::Text(text(host, self.body)?),
        ];

        record(host, REPLY, fields)
    }
}

/// Sends a request, and gives who answered in the end with the answer. No message holds more of an
/// address than its host, because the rest can be as secret as a header.
fn ask(
    host: &mut Host<'_>,
    method: Method,
    address: Ref,
    body: Ref,
    headers: Ref,
    limit: Amount,
) -> Attempt<(Site, Reply)> {
    let address = text_in(host, address)?;

    let Some((address, site)) = parsed(&address.of) else {
        return Ok(Err("this is no address of a host. Write a whole one, as in `https://example.com/page`, without a name or a password in it".to_owned()));
    };

    let hosts = host.data().shared.reach.hosts.clone();

    if !hosts.allow(&site) {
        return Ok(Err(may_not_connect(&site)));
    }

    let Some(until) = limit.until() else {
        return Ok(Err(format!("cannot ask `{site}` within {limit}. It needs some time")));
    };

    let body = if body.is_none() { Value::None } else { take(host, body)? };

    let (body, body_charge) = match body {
        Value::None => (String::new(), None),

        Value::Text(body) => {
            let charge = reserve(host, body.of.len())?;

            (body.of.to_string(), Some(charge))
        }

        _ => return Err(wrong("a body that is no text")),
    };

    if !body.is_empty() && matches!(method, Method::GET | Method::HEAD) {
        return Ok(Err(format!(
            "`{method}` sends no body. `POST` does, and so do `PUT` and `PATCH`"
        )));
    }

    let (headers, headers_charge) = match headers_in(host, headers)? {
        Ok(headers) => headers,
        Err(problem) => return Ok(Err(problem)),
    };

    if host.data().shared.is_stopping.load(Ordering::Relaxed) {
        return Err(Stop::because(Why::Interrupted));
    }

    let Some(open) = Open::new(&host.data().shared.requests) else {
        return Ok(Err(format!(
            "cannot ask `{site}`: {MOST_REQUESTS} other requests are still open. A longer limit leaves fewer of them behind"
        )));
    };

    let first = site.clone();
    let charges = body_charge.into_iter().chain(headers_charge).collect();
    let request = Request { method, address, site, headers, body, charges };
    let (give, events) = sync_channel(WAITING);

    // Nothing else can end a wait for the network. Once nobody takes what it gives, the thread ends
    // with its next piece, or soon after the limit.
    let started = thread::Builder::new().spawn(move || {
        let _open = open;
        let ended = exchange(&hosts, request, limit, until, &give);
        let _ = give.send(Event::Ended(ended));
    });

    if let Err(error) = started {
        return Ok(Err(format!("cannot ask `{first}`: {}", cause(&error))));
    }

    receive(host, &events, &first, limit, until)
}

/// The headers of a program, which can hold secrets: no message shows what is in them.
fn headers_in(host: &mut Host<'_>, headers: Ref) -> Attempt<(HeaderMap, Option<Charge>)> {
    let entries = match take(host, headers)? {
        Value::None => return Ok(Ok((HeaderMap::new(), None))),
        Value::Map(entries) => entries,
        _ => return Err(wrong("headers that are no map")),
    };

    let mut headers = HeaderMap::new();
    let mut length = 0;

    if entries.of.entries().count() > MOST_HEADERS {
        return Ok(Err(format!("a request has at most {MOST_HEADERS} headers")));
    }

    for (name, value) in entries.of.entries() {
        let Value::Text(value) = value else {
            return Err(wrong("a header that is no text"));
        };

        length += name.of.len() + value.of.len();

        if length > MOST_HEADER_BYTES {
            return Ok(Err(format!(
                "the headers of a request have at most {} KB",
                MOST_HEADER_BYTES / 1000
            )));
        }

        let (Ok(name), Ok(mut value)) =
            (HeaderName::from_bytes(name.of.as_bytes()), HeaderValue::from_str(&value.of))
        else {
            return Ok(Err("a header has something in it that cannot be sent, such as a new line, or a space in its name".to_owned()));
        };

        if let Some(ours) = OURS.iter().find(|ours| **ours == name) {
            return Ok(Err(format!("a program cannot set the header `{ours}`. Keela writes it")));
        }

        value.set_sensitive(true);

        if headers.insert(name.clone(), value).is_some() {
            return Ok(
                Err("a header is there twice, with small and with large letters".to_owned()),
            );
        }
    }

    let entries = headers.len() * size_of::<(HeaderName, HeaderValue)>();
    let charge = reserve(host, 2 * (length + entries))?;

    Ok(Ok((headers, Some(charge))))
}

fn parsed(address: &str) -> Option<(Uri, Site)> {
    let address: Uri = address.parse().ok()?;
    let site = Site::of(&address)?;

    Some((address, site))
}

fn may_not_connect(site: &Site) -> String {
    format!(
        "this program may not connect to `{site}`. Add it to `connect = [...]` in the `allow` of its main file"
    )
}

/// Takes an answer as it arrives, and stops waiting when another round stopped the program.
fn receive(
    host: &mut Host<'_>,
    events: &Receiver<Event>,
    asked: &Site,
    limit: Amount,
    until: Instant,
) -> Attempt<(Site, Reply)> {
    let mut began = None;
    let mut kept = Pieces::default();

    loop {
        if host.data().shared.is_stopping.load(Ordering::Relaxed) {
            return Err(Stop::because(Why::Interrupted));
        }

        // A lookup has no limit, and one for a body starts again each time that a slow host takes a part.
        if Instant::now() >= until {
            return Ok(Err(too_slow(asked, limit)));
        }

        match events.recv_timeout(LOOK) {
            Ok(Event::Began(site, status, headers)) => began = Some((site, status, headers)),
            Ok(Event::Piece(piece)) => kept.add(host, piece)?,
            Ok(Event::Ended(Ok(()))) => break,
            Ok(Event::Ended(Err(problem))) => return Ok(Err(problem)),

            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(wrong("a request crashed")),
        }
    }

    let (site, status, headers) = began.ok_or_else(|| wrong("an answer never began"))?;

    let Ok(body) = String::from_utf8(kept.whole(host)?) else {
        return Ok(Err(format!("cannot read what `{site}` answered: it is not text")));
    };

    Ok(Ok((site, Reply { status, headers, body })))
}

/// Sends a request, and again for each redirect, until somebody answers.
fn exchange(
    hosts: &Hosts,
    mut request: Request,
    limit: Amount,
    until: Instant,
    give: &SyncSender<Event>,
) -> Result<(), String> {
    for _ in 0..=MOST_REDIRECTS {
        let site = request.site.clone();
        let verify = hosts.verify(&site);

        let through = proxy_for(&request.address, verify)
            .map_err(|why| format!("cannot ask `{site}`: {why}"))?;

        let failed = |error: &ureq::Error| message_for(error, &site, through.as_ref(), Some(limit));

        let answer =
            send(&request, verify, through.as_ref(), until).map_err(|error| failed(&error))?;

        let Some(target) = target_of(&answer) else {
            return pass_on(answer, &site, give, failed);
        };

        request = request.redirected(answer.status(), &target, hosts)?;
    }

    Err(format!("`{}` sends this on again and again", request.site))
}

fn pass_on(
    answer: Response<Body>,
    site: &Site,
    give: &SyncSender<Event>,
    failed: impl Fn(&ureq::Error) -> String,
) -> Result<(), String> {
    let (parts, body) = answer.into_parts();
    let mut body = body.into_reader();
    let mut length = 0;

    // Nobody takes it any more when the program stopped, and then nobody reads the end either.
    let mut goes_on = give.send(Event::Began(site.clone(), parts.status, parts.headers)).is_ok();

    while goes_on {
        let mut piece = vec![0; PIECE_BYTES];
        let read = body.read(&mut piece).map_err(|error| failed(&error.into()))?;

        if read == 0 {
            break;
        }

        length += read;

        if length > MOST_BYTES {
            return Err(format!("`{site}` answered with more than {} MB", MOST_BYTES / 1_000_000));
        }

        piece.truncate(read);
        goes_on = give.send(Event::Piece(piece)).is_ok();
    }

    Ok(())
}

fn send(
    request: &Request,
    verify: bool,
    through: Option<&Through>,
    until: Instant,
) -> Result<Response<Body>, ureq::Error> {
    let tls = TlsConfig::builder().disable_verification(!verify).build();

    let config = Agent::config_builder()
        .tls_config(tls)
        .proxy(through.map(|through| through.proxy.clone()))
        .timeout_global(Some(until.saturating_duration_since(Instant::now())))
        .http_status_as_error(false)
        // Each of them is a new request, which needs a permission of its own.
        .max_redirects(0)
        .max_redirects_will_error(false)
        // One that was kept can be gone by the next request, which could then arrive twice.
        .max_idle_connections(0)
        .user_agent(concat!("keela/", env!("CARGO_PKG_VERSION")))
        .accept_encoding(AutoHeaderValue::None)
        .build();

    let lookup = Lookup(DefaultResolver::default());
    let agent = Agent::with_parts(config, DefaultConnector::default(), lookup);
    let address = &request.address;

    let mut begun = match request.method {
        Method::HEAD => agent.head(address),
        Method::DELETE => agent.delete(address),
        Method::OPTIONS => agent.options(address),
        Method::POST => return with_body(agent.post(address), request),
        Method::PUT => return with_body(agent.put(address), request),
        Method::PATCH => return with_body(agent.patch(address), request),
        _ => agent.get(address),
    };

    if !request.body.is_empty() {
        return with_body(begun.force_send_body(), request);
    }

    if let Some(headers) = begun.headers_mut() {
        headers.extend(request.headers.clone());
    }

    begun.call()
}

fn with_body(
    mut begun: ureq::RequestBuilder<ureq::typestate::WithBody>,
    request: &Request,
) -> Result<Response<Body>, ureq::Error> {
    if let Some(headers) = begun.headers_mut() {
        headers.extend(request.headers.clone());
    }

    if request.body.is_empty() { begun.send_empty() } else { begun.send(request.body.as_str()) }
}

/// Where an answer sends the program on to, if it does.
fn target_of(answer: &Response<Body>) -> Option<String> {
    let is_redirect = matches!(answer.status().as_u16(), 301 | 302 | 303 | 307 | 308);
    let target = answer.headers().get(LOCATION).filter(|_| is_redirect)?;

    // What makes no sense here is found out when it is taken apart.
    Some(String::from_utf8_lossy(target.as_bytes()).into_owned())
}

impl Request {
    /// The request that a redirect asks for.
    fn redirected(self, status: StatusCode, target: &str, hosts: &Hosts) -> Result<Self, String> {
        let from = &self.site;

        let Some((address, site)) = parsed(&joined(&self.address, target)) else {
            return Err(format!("`{from}` sends this on to an address that cannot be used"));
        };

        if !hosts.allow(&site) {
            return Err(format!("`{from}` sends this on, and {}", may_not_connect(&site)));
        }

        // What browsers do. Anything else would report a success for something that never happened.
        let repeats = match status {
            StatusCode::SEE_OTHER => matches!(self.method, Method::GET | Method::HEAD),
            StatusCode::MOVED_PERMANENTLY | StatusCode::FOUND => self.method != Method::POST,
            _ => true,
        };

        let mut headers = self.headers;

        if !repeats {
            headers.remove(CONTENT_TYPE);
        }

        if site != self.site {
            headers = headers
                .into_iter()
                .filter_map(|(name, value)| Some((name?, value)))
                .filter(|(name, _)| HARMLESS.contains(name))
                .collect();
        }

        Ok(Self {
            method: if repeats { self.method } else { Method::GET },
            body: if repeats { self.body } else { String::new() },
            address,
            site,
            headers,
            charges: self.charges,
        })
    }
}

/// The whole address that a redirect means, which can be a part of one.
fn joined(from: &Uri, target: &str) -> String {
    let scheme = from.scheme_str().unwrap_or_default();

    let authority = from.authority().map_or("", |authority| authority.as_str());
    let end = target.find(['/', '?', '#']).unwrap_or(target.len());

    if target[..end].contains(':') {
        return target.to_owned();
    }

    if target.starts_with("//") {
        return format!("{scheme}:{target}");
    }

    if target.is_empty() || target.starts_with(['?', '#']) {
        return format!("{scheme}://{authority}{}{target}", from.path());
    }

    let end = target.find(['?', '#']).unwrap_or(target.len());
    let (path, rest) = target.split_at(end);
    let folder = from.path().rsplit_once('/').map_or("", |(folder, _)| folder);

    let whole = if path.starts_with('/') { path.to_owned() } else { format!("{folder}/{path}") };

    format!("{scheme}://{authority}{}{rest}", without_dots(&whole))
}

/// A path without `.` and `..`, which mean the same as in a folder.
fn without_dots(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();

    for part in path.split('/').skip(1) {
        match part {
            "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }

    let ends_in_folder = path.ends_with("/.") || path.ends_with("/..");

    format!("/{}{}", parts.join("/"), if ends_in_folder && !parts.is_empty() { "/" } else { "" })
}

/// What went wrong, without anything of the address but its host. The library puts more into its own
/// words, so those are never used.
fn message_for(
    error: &ureq::Error,
    site: &Site,
    through: Option<&Through>,
    limit: Option<Amount>,
) -> String {
    if let Some(why) = through.and_then(|through| about_proxy(error, through)) {
        return format!("cannot ask `{site}`: {why}");
    }

    let why = match error {
        ureq::Error::Timeout(_) => {
            return match limit {
                Some(limit) => too_slow(site, limit),
                None => format!("`{site}` took too long. Try again with a better connection"),
            };
        }

        ureq::Error::Io(error) => {
            // The library hides some of its own errors in one of the system.
            let inner = error.get_ref();

            if let Some(inner) = inner.and_then(|inner| inner.downcast_ref::<ureq::Error>()) {
                return message_for(inner, site, through, limit);
            }

            match inner.and_then(|inner| inner.downcast_ref::<rustls::Error>()) {
                Some(error) => about_encryption(error, limit.is_some()),
                None => about_connection(error),
            }
        }

        ureq::Error::Rustls(error) => about_encryption(error, limit.is_some()),
        ureq::Error::HostNotFound => "there is no such host, or no network".to_owned(),
        ureq::Error::ConnectionFailed => "nobody answers there".to_owned(),

        ureq::Error::LargeResponseHeader(..) => "its answer has too many headers".to_owned(),
        ureq::Error::BodyStalled => "it stopped in the middle of its answer".to_owned(),
        _ => "it answered with something that is no HTTP".to_owned(),
    };

    // Nobody can tell which of the two it was.
    match through {
        Some(Through { name, .. }) => {
            format!("cannot ask `{site}` through the proxy in `{name}`: {why}")
        }

        None => format!("cannot ask `{site}`: {why}"),
    }
}

/// What went wrong with the proxy, if it was that. Nothing that is said about the host would help then.
fn about_proxy(error: &ureq::Error, through: &Through) -> Option<String> {
    let name = through.name;

    // The library hides some errors in one of the system.
    let (is_away, encryption) = match error {
        ureq::Error::Io(error) => (
            matches!(
                error.kind(),
                ErrorKind::ConnectionRefused
                    | ErrorKind::HostUnreachable
                    | ErrorKind::NetworkUnreachable
            ),
            error.get_ref().and_then(|inner| inner.downcast_ref::<rustls::Error>()),
        ),

        ureq::Error::Rustls(error) => (false, Some(error)),
        error => (matches!(error, ureq::Error::ConnectionFailed), None),
    };

    if is_away {
        return Some(format!("the proxy in `{name}` does not answer"));
    }

    // Both can have a certificate, and the library does not say whose it is.
    if through.is_encrypted && matches!(encryption, Some(rustls::Error::InvalidCertificate(_))) {
        return Some(format!(
            "the certificate of the proxy in `{name}`, or that of the host behind it, cannot be trusted"
        ));
    }

    match error {
        ureq::Error::HostNotFound => {
            Some(format!("there is no such host as the proxy in `{name}`, or no network"))
        }

        ureq::Error::InvalidProxyUrl | ureq::Error::ConnectProxyFailed(_) => {
            Some(format!("the proxy in `{name}` does not let it through"))
        }

        _ => None,
    }
}

fn too_slow(site: &Site, limit: Amount) -> String {
    format!("`{site}` took longer than {limit}. It can get more time as the last value")
}

fn about_connection(error: &io::Error) -> String {
    match error.kind() {
        ErrorKind::ConnectionRefused => "nobody answers there".to_owned(),

        ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::BrokenPipe
        | ErrorKind::UnexpectedEof => "it ended the connection too early".to_owned(),

        // What the system says about itself holds nothing of the request.
        _ if error.raw_os_error().is_some() => cause(error),
        _ => "it answered with something that is no HTTP".to_owned(),
    }
}

/// Only a program has an `allow` that could leave a check out.
fn about_encryption(error: &rustls::Error, is_of_program: bool) -> String {
    let rustls::Error::InvalidCertificate(why) = error else {
        return "no encrypted connection came about".to_owned();
    };

    let why = match why {
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
            "its certificate has expired"
        }

        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            "its certificate is for another host"
        }

        why if is_of_program && signs_itself(why) => {
            "nobody that is trusted signed its certificate. For a machine of your own, `connect_unverified` in the `allow` leaves this check out"
        }

        _ => "its certificate cannot be trusted",
    };

    why.to_owned()
}

fn signs_itself(why: &CertificateError) -> bool {
    match why {
        CertificateError::UnknownIssuer => true,

        // What common tools make for a machine of one's own. The name of this reason is not public.
        CertificateError::Other(why) => why.to_string().contains("CaUsedAsEndEntity"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_redirect_can_be_a_part_of_an_address() {
        let tries = [
            ("https://b.example/c", "https://b.example/c"),
            ("//b.example/c", "https://b.example/c"),
            ("/c?d=/../e", "https://a.example:8443/c?d=/../e"),
            ("c", "https://a.example:8443/one/c"),
            ("../c/./d", "https://a.example:8443/c/d"),
            ("../../../c", "https://a.example:8443/c"),
            ("..", "https://a.example:8443/"),
            ("?c", "https://a.example:8443/one/two?c"),
            ("", "https://a.example:8443/one/two"),
            ("c?to=https://b.example", "https://a.example:8443/one/c?to=https://b.example"),
            ("javascript:alert(1)", "javascript:alert(1)"),
        ];

        let from = "https://a.example:8443/one/two?x".parse().unwrap();

        for (target, wanted) in tries {
            assert_eq!(joined(&from, target), wanted, "{target}");
        }
    }

    #[test]
    fn a_failure_of_the_proxy_does_not_blame_the_host() {
        let through = |is_encrypted| Through {
            proxy: ureq::Proxy::new("http://me:secret@proxy.example").unwrap(),
            name: "HTTPS_PROXY",
            is_encrypted,
        };

        let untrusted = || {
            ureq::Error::Rustls(rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer))
        };

        let tries = [
            (ureq::Error::HostNotFound, true, "no such host as the proxy in `HTTPS_PROXY`"),
            (ureq::Error::ConnectionFailed, false, "the proxy in `HTTPS_PROXY` does not answer"),
            (
                ureq::Error::ConnectProxyFailed("secret".to_owned()),
                false,
                "the proxy in `HTTPS_PROXY` does not let it through",
            ),
            (
                untrusted(),
                true,
                "the certificate of the proxy in `HTTPS_PROXY`, or that of the host",
            ),
            (
                ureq::Error::Rustls(rustls::Error::HandshakeNotComplete),
                true,
                "through the proxy in `HTTPS_PROXY`: no encrypted connection came about",
            ),
            (
                io::Error::from(ErrorKind::NetworkUnreachable).into(),
                false,
                "the proxy in `HTTPS_PROXY` does not answer",
            ),
            (
                io::Error::from(ErrorKind::ConnectionReset).into(),
                false,
                "through the proxy in `HTTPS_PROXY`: it ended the connection too early",
            ),
            // Without encryption on the way to the proxy, only the host has a certificate.
            (untrusted(), false, "`connect_unverified`"),
        ];

        let (_, site) = parsed("https://a.example/secret").unwrap();

        for (error, is_encrypted, wanted) in tries {
            let text = message_for(&error, &site, Some(&through(is_encrypted)), Some(USUAL_LIMIT));

            assert!(text.contains(wanted), "{text}");
            assert!(!text.contains("secret"), "{text}");
        }
    }

    #[test]
    fn only_so_many_requests_are_open() {
        let count = Arc::default();
        let mut open: Vec<_> = (0..MOST_REQUESTS).map_while(|_| Open::new(&count)).collect();

        assert_eq!(open.len(), MOST_REQUESTS);
        assert!(Open::new(&count).is_none());

        open.pop();

        assert!(Open::new(&count).is_some());
    }

    #[test]
    fn another_host_gets_no_secrets() {
        let hosts = Hosts::new(&["a.example".to_owned(), "b.example".to_owned()], &[]);

        let redirected = |status, target: &str| {
            let (address, site) = parsed("https://a.example/one").unwrap();

            let headers = [
                ("authorization", "secret"),
                ("x-key", "secret"),
                ("accept", "text/plain"),
                ("content-type", "text/csv"),
            ]
            .map(|(name, value)| (HeaderName::from_static(name), HeaderValue::from_static(value)));

            let request = Request {
                method: Method::POST,
                address,
                site,
                headers: headers.into_iter().collect(),
                body: "a,b".to_owned(),
                charges: Vec::new(),
            };

            request.redirected(status, target, &hosts).map(|request| {
                let mut names: Vec<_> = request.headers.keys().map(HeaderName::to_string).collect();

                names.sort();

                format!(
                    "{} {} [{}] {}",
                    request.method,
                    request.address,
                    request.body,
                    names.join(" ")
                )
            })
        };

        assert_eq!(
            redirected(StatusCode::PERMANENT_REDIRECT, "/two").unwrap(),
            "POST https://a.example/two [a,b] accept authorization content-type x-key"
        );

        assert_eq!(
            redirected(StatusCode::TEMPORARY_REDIRECT, "https://b.example/").unwrap(),
            "POST https://b.example/ [a,b] accept content-type"
        );

        assert_eq!(
            redirected(StatusCode::FOUND, "https://b.example/").unwrap(),
            "GET https://b.example/ [] accept"
        );

        for (target, wanted) in [
            ("https://c.example/?key=secret", "may not connect to `c.example`"),
            ("http://a.example/", "may not connect to `http://a.example`"),
            ("https://me:secret@b.example/", "an address that cannot be used"),
            ("ftp://b.example/", "an address that cannot be used"),
        ] {
            let problem = redirected(StatusCode::FOUND, target).unwrap_err();

            assert!(problem.contains(wanted) && !problem.contains("secret"), "{target}: {problem}");
        }
    }
}
