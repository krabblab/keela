//! What programs do with other machines. Each test has a server of its own on this one.

#![expect(clippy::disallowed_types, reason = "these are the servers that programs ask")]

mod support;

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rcgen::{BasicConstraints, CertificateParams, IsCa, KeyPair};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use support::run_main;

/// Keeps every request that arrived, and answers by its path.
#[derive(Clone)]
struct Server {
    port: u16,
    seen: Arc<Mutex<Vec<String>>>,
}

/// What to answer to a request, of which `{port}` is replaced.
type Answers = fn(&str) -> String;

fn ok(body: &str) -> String {
    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}", body.len())
}

fn moved(status: u16, target: &str) -> String {
    format!("HTTP/1.1 {status} Moved\r\nLocation: {target}\r\nContent-Length: 0\r\n\r\n")
}

impl Server {
    fn plain(answers: Answers) -> Self {
        Self::start(answers, None)
    }

    fn encrypted(answers: Answers, is_ca: IsCa) -> Self {
        let mut certificate = CertificateParams::new(vec!["localhost".to_owned()]).unwrap();

        certificate.is_ca = is_ca;

        let pair = KeyPair::generate().unwrap();
        let made = certificate.self_signed(&pair).unwrap();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pair.serialize_der()));

        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());

        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![made.der().clone()], key)
            .unwrap();

        Self::start(answers, Some(Arc::new(config)))
    }

    fn start(answers: Answers, encryption: Option<Arc<ServerConfig>>) -> Self {
        // `localhost` leads to IPv6 first on some machines, and a test asks for this address by number.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Self { port: listener.local_addr().unwrap().port(), seen: Arc::default() };
        let itself = server.clone();

        thread::spawn(move || {
            for stream in listener.incoming() {
                let (server, encryption) = (itself.clone(), encryption.clone());

                thread::spawn(move || {
                    let stream = stream.unwrap();

                    match encryption {
                        None => server.answer(stream, answers),

                        Some(config) => {
                            let session = ServerConnection::new(config).unwrap();

                            server.answer(StreamOwned::new(session, stream), answers);
                        }
                    }
                });
            }
        });

        server
    }

    fn answer(&self, mut stream: impl Read + Write, answers: Answers) {
        let mut request = Vec::new();
        let mut piece = [0; 4096];

        // Somebody who does not trust the certificate leaves before asking anything.
        while !is_whole(&request) {
            match stream.read(&mut piece) {
                Ok(0) | Err(_) => return,
                Ok(read) => request.extend(&piece[..read]),
            }
        }

        let request = String::from_utf8(request).unwrap();
        let answer = answers(&request).replace("{port}", &self.port.to_string());

        self.seen.lock().unwrap().push(request);

        let _ = stream.write_all(answer.as_bytes()).and_then(|()| stream.flush());
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }

    /// Runs `code` in a program that may connect to this server, and to what else it says.
    fn run(&self, allow: &str, code: &str) -> String {
        let source = format!("allow {{ {allow} }}\n\nfn main() -> Result {{\n{code}\n}}\n");

        run_main(&source.replace("{port}", &self.port.to_string())).text
    }
}

fn is_whole(request: &[u8]) -> bool {
    let text = String::from_utf8_lossy(request).to_lowercase();

    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return false;
    };

    let length = head.lines().find_map(|line| line.strip_prefix("content-length: "));

    body.len() >= length.map_or(0, |length| length.parse().unwrap())
}

const PLAIN: &str = r#"connect = ["http://localhost:{port}"]"#;

#[test]
fn a_program_asks_the_hosts_it_may() {
    let server = Server::plain(|request| {
        if request.starts_with("GET /page?a=b ") {
            return ok("a page");
        }

        if request.starts_with("POST /new ") {
            return ok("made");
        }

        "HTTP/1.1 404 Not Found\r\nX-Two: one\r\nX-Two: two\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nnone\r\n0\r\n\r\n".to_owned()
    });

    let text = server.run(
        PLAIN,
        r#"
  const at = "http://localhost:{port}"

  print(http.get("{at}/page?a=b", { "X-Key" = "abc" })?)
  print(http.post("{at}/new", "[1]", { "Content-Type" = "application/json" }, 5.seconds)?)

  const reply = http.send("DELETE", "{at}/old", "why")?

  print("{reply.status} {reply.body} {reply.headers.get("x-two") else "?"}")"#,
    );

    assert_eq!(text, "a page\nmade\n404 none one, two\n");

    let seen = server.seen();

    assert!(seen[0].contains("x-key: abc\r\n") && seen[0].contains("user-agent: keela/"));
    assert!(seen[1].contains("content-type: application/json\r\n") && seen[1].ends_with("[1]"));
    assert!(seen[2].starts_with("DELETE /old ") && seen[2].ends_with("why"), "{}", seen[2]);
}

#[test]
fn a_redirect_needs_a_permission_of_its_own() {
    let server = Server::plain(|request| match request.split(' ').nth(1).unwrap() {
        "/start" => moved(302, "/end?key=secret"),
        "/away" => moved(302, "http://127.0.0.1:{port}/end?key=secret"),
        "/again" => moved(307, "/again"),
        _ => ok("the end"),
    });

    let ask = |path: &str| {
        format!(
            "  print(http.post(\"http://localhost:{{port}}/{path}\", \"text\", {{ \"X-Key\" = \"secret\" }}) else error {{\n    print(error.message)\n\n    return\n  }})"
        )
    };

    assert_eq!(server.run(PLAIN, &ask("start")), "the end\n");
    assert!(server.seen()[1].starts_with("GET /end?key=secret "));
    assert!(server.seen()[1].contains("x-key: secret"));

    let refused = server.run(PLAIN, &ask("away"));

    assert_eq!(
        refused,
        format!(
            "`http://localhost:{0}` sends this on, and this program may not connect to `http://127.0.0.1:{0}`. Add it to `connect = [...]` in the `allow` of its main file\n",
            server.port
        )
    );

    assert_eq!(server.seen().len(), 3, "nobody asked the other host");

    // One that it may ask as well learns nothing that was for the first.
    let both = r#"connect = ["http://localhost:{port}", "http://127.0.0.1:{port}"]"#;

    assert_eq!(server.run(both, &ask("away")), "the end\n");
    assert!(!server.seen()[4].contains("x-key"), "{}", server.seen()[4]);

    assert!(server.run(PLAIN, &ask("again")).contains("sends this on again and again"));
}

#[test]
fn a_request_that_goes_wrong_is_a_failure_without_secrets() {
    let server = Server::plain(|request| match request.split(' ').nth(1).unwrap() {
        "/binary" => "HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\n\u{0}".replace('\0', "\u{80}"),

        "/large" => {
            format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{}", "a".repeat(10_000_001))
        }

        "/short" => "HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc".to_owned(),
        "/nonsense" => "hello\r\n\r\n".to_owned(),
        "/none" => String::new(),

        "/slow" => {
            thread::sleep(Duration::from_secs(20));

            ok("late")
        }

        _ => "HTTP/1.1 401 Unauthorized\r\nContent-Length: 6\r\n\r\nsecret".to_owned(),
    });

    let site = "`http://localhost:{port}`";
    let at = "\"http://localhost:{port}";

    let tries = [
        (
            format!("get({at}/?key=secret\")"),
            format!("{site} answered with status 401 (Unauthorized)"),
        ),
        (
            format!("get({at}/binary\")"),
            format!("cannot read what {site} answered: it is not text"),
        ),
        (format!("get({at}/large\")"), format!("{site} answered with more than 10 MB")),
        (
            format!("get({at}/short\")"),
            format!("cannot ask {site}: it ended the connection too early"),
        ),
        (
            format!("get({at}/nonsense\")"),
            format!("cannot ask {site}: it answered with something that is no HTTP"),
        ),
        (
            format!("get({at}/none\")"),
            format!("cannot ask {site}: it ended the connection too early"),
        ),
        (
            format!("get({at}/slow\", {{}}, 0.3.seconds)"),
            format!("{site} took longer than 300 milliseconds"),
        ),
        (format!("get({at}/\", {{}}, 0.seconds)"), "It needs some time".to_owned()),
        (
            "get(\"https://localhost:{port}/secret\")".to_owned(),
            "may not connect to `localhost:{port}`. Add it to `connect = [...]`".to_owned(),
        ),
        (
            "get(\"https://example.com/secret\")".to_owned(),
            "may not connect to `example.com`".to_owned(),
        ),
        (
            "get(\"http://me:secret@localhost:{port}/\")".to_owned(),
            "this is no address of a host".to_owned(),
        ),
        ("get(\"localhost:{port}/secret\")".to_owned(), "this is no address of a host".to_owned()),
        ("get(\"file:///secret\")".to_owned(), "this is no address of a host".to_owned()),
        (
            format!("send(\"https://secret\", {at}/\")"),
            "the first value has to be a method, which is one of `GET`".to_owned(),
        ),
        (format!("send(\"CONNECT\", {at}/\")"), "the first value has to be a method".to_owned()),
        (format!("send(\"GET\", {at}/\", \"secret\")"), "`GET` sends no body".to_owned()),
        (
            format!("get({at}/\", {{ \"Host\" = \"secret\" }})"),
            "cannot set the header `host`".to_owned(),
        ),
        (
            format!("get({at}/\", {{ \"X-Key\" = \"secret\\nHost: other\" }})"),
            "a header has something in it that cannot be sent".to_owned(),
        ),
        (
            format!("get({at}/\", {{ \"X-Key: secret\" = \"a\" }})"),
            "a header has something in it that cannot be sent".to_owned(),
        ),
        (
            format!("get({at}/\", {{ \"x-key\" = \"secret\", \"X-Key\" = \"b\" }})"),
            "a header is there twice".to_owned(),
        ),
    ];

    for (call, wanted) in tries {
        let code = format!(
            "  http.{call} else error {{\n    print(error.message)\n\n    return\n  }}\n  print(\"it worked\")"
        );

        let text = server.run(PLAIN, &code);
        let wanted = wanted.replace("{port}", &server.port.to_string());

        assert!(text.contains(&wanted), "{call}: {text}");
        assert!(!text.contains("secret"), "{call}: {text}");
    }
}

#[test]
fn a_certificate_is_checked_unless_the_program_says_otherwise() {
    let server = Server::encrypted(|_| ok("private"), IsCa::NoCa);

    let code = "  print(http.get(\"https://localhost:{port}/\") else error { error.message })";

    let checked = server.run(r#"connect = ["localhost:{port}"]"#, code);

    assert!(checked.contains("nobody that is trusted signed its certificate"), "{checked}");
    assert!(server.seen().is_empty(), "nothing was sent before");

    assert_eq!(server.run(r#"connect_unverified = ["localhost:{port}"]"#, code), "private\n");

    let both = r#"connect = ["localhost:{port}"], connect_unverified = ["localhost:{port}"]"#;

    assert_eq!(server.run(both, code), checked, "the stricter one counts");

    // This is what `openssl req -x509` makes.
    let common = Server::encrypted(|_| ok("private"), IsCa::Ca(BasicConstraints::Unconstrained));
    let checked = common.run(r#"connect = ["localhost:{port}"]"#, code);

    assert!(checked.contains("`connect_unverified` in the `allow`"), "{checked}");
}

#[test]
fn a_redirect_reports_no_success_for_what_never_happened() {
    let server = Server::plain(|request| match request.split(' ').nth(1).unwrap() {
        "/moved" => moved(301, "/end"),
        "/other" => moved(303, "/end"),
        _ => ok(""),
    });

    let ask = |method: &str, path: &str| {
        server.run(
            PLAIN,
            &format!("  http.send(\"{method}\", \"http://localhost:{{port}}/{path}\", \"\")?"),
        );

        let last = server.seen().pop().unwrap();

        last.split(' ').next().unwrap().to_owned()
    };

    assert_eq!(ask("DELETE", "moved"), "DELETE");
    assert_eq!(ask("PUT", "moved"), "PUT");
    assert_eq!(ask("POST", "moved"), "GET");
    assert_eq!(ask("DELETE", "other"), "GET");
    assert_eq!(ask("HEAD", "other"), "HEAD");
}

#[test]
fn the_limit_also_ends_a_body_that_a_host_takes_slowly() {
    let listener = TcpListener::bind("localhost:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut piece = [0; 64 * 1024];

        while stream.read(&mut piece).is_ok_and(|read| read > 0) {
            thread::sleep(Duration::from_millis(100));
        }
    });

    let start = Instant::now();

    let text = run_main(&format!(
        "allow {{ connect = [\"http://localhost:{port}\"] }}\n\nfn main() {{\n  var body = \"0123456789\"\n\n  for round in 1 to 19 {{\n    body = \"{{body}}{{body}}\"\n  }}\n\n  print(http.post(\"http://localhost:{port}/\", body, {{}}, 1.seconds) else error {{ error.message }})\n}}\n"
    ))
    .text;

    assert!(text.contains("took longer than 1 second"), "{text}");
    assert!(start.elapsed() < Duration::from_secs(4), "it took {:?}", start.elapsed());
}

#[test]
fn a_request_has_no_endless_headers() {
    let server = Server::plain(|_| ok("fine"));

    let ask = |count: usize, value: &str| {
        let headers: Vec<_> =
            (0..count).map(|number| format!("\"X-{number}\" = \"{value}\"")).collect();

        server.run(
            PLAIN,
            &format!(
                "  print(http.get(\"http://localhost:{{port}}/\", {{ {} }}) else error {{ error.message }})",
                headers.join(", ")
            ),
        )
    };

    assert_eq!(ask(100, "a"), "fine\n");
    assert_eq!(ask(101, "a"), "a request has at most 100 headers\n");
    assert_eq!(ask(1, &"a".repeat(32_000)), "the headers of a request have at most 32 KB\n");
}

#[test]
fn nobody_who_answers_is_a_failure() {
    // The near end of an open connection. Nothing listens there, and no other test can get this port meanwhile.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let held = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let port = held.local_addr().unwrap().port();

    assert_eq!(
        TcpStream::connect(("localhost", port)).unwrap_err().kind(),
        ErrorKind::ConnectionRefused
    );

    // No name has a part this long, so nobody has to be asked for it.
    let nowhere = format!("{}.example", "a".repeat(70));

    let text = run_main(&format!(
        "allow {{ connect = [\"{nowhere}\"] }}\n\nfn main() {{\n  print(http.get(\"https://{nowhere}/secret\") else error {{ error.message }})\n}}\n"
    ))
    .text;

    assert_eq!(text, format!("cannot ask `{nowhere}`: there is no such host, or no network\n"));

    let text = run_main(&format!(
        "allow {{ connect = [\"http://localhost:{port}\"] }}\n\nfn main() {{\n  print(http.get(\"http://localhost:{port}/secret\") else error {{ error.message }})\n}}\n"
    ))
    .text;

    assert_eq!(text, format!("cannot ask `http://localhost:{port}`: nobody answers there\n"));
}

#[test]
fn a_program_that_stops_does_not_wait_for_an_answer() {
    let server = Server::plain(|_| {
        thread::sleep(Duration::from_secs(30));

        ok("late")
    });

    let start = Instant::now();

    let text = server.run(
        PLAIN,
        r#"
  parallel for number in [1, 0] {
    if number == 0 {
      print("{1 / number}")
    }

    http.get("http://localhost:{port}/") else ""
  }"#,
    );

    assert!(text.contains("divide"), "{text}");
    assert!(start.elapsed() < Duration::from_secs(10), "it waited");
}
