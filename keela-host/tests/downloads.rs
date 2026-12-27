//! Getting the program of a target, from hosts that are made up here. No test asks a real one.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Cursor, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use flate2::Compression;
use flate2::write::GzEncoder;
use keela_host::{Answer, Downloads, Reach, build_for, checksum, open_into};
use keela_target::{Archive, Install, ONLY, Processor, System};
use serde_json::{from_value, json};
use tar::{EntryType, Header};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// Hosts that say what a test wants, and that remember who asked.
#[derive(Default)]
struct Hosts {
    pages: BTreeMap<String, Page>,
    asked: RefCell<Vec<String>>,
}

enum Page {
    Says(Vec<u8>),
    LeadsTo(String),
    Fails(u16),
}

impl Hosts {
    fn with(pages: &[(&str, Page)]) -> Self {
        let own = |page: &Page| match page {
            Page::Says(bytes) => Page::Says(bytes.clone()),
            Page::LeadsTo(to) => Page::LeadsTo(to.clone()),
            Page::Fails(status) => Page::Fails(*status),
        };

        let pages = pages.iter().map(|(at, page)| ((*at).to_owned(), own(page))).collect();

        Self { pages, ..Self::default() }
    }
}

impl Reach for Hosts {
    fn get(&self, address: &str, _: Duration) -> Result<Answer, String> {
        self.asked.borrow_mut().push(address.to_owned());

        let (status, leads_to, bytes) = match self.pages.get(address) {
            Some(Page::Says(bytes)) => (200, None, bytes.clone()),
            Some(Page::LeadsTo(to)) => (302, Some(to.clone()), Vec::new()),
            Some(Page::Fails(status)) => (*status, None, Vec::new()),
            None => (404, None, Vec::new()),
        };

        let length = Some(bytes.len() as u64);

        Ok(Answer { status, leads_to, length, body: Box::new(Cursor::new(bytes)) })
    }
}

fn says(text: &str) -> Page {
    Page::Says(text.as_bytes().to_vec())
}

fn install(read: &serde_json::Value, sha256: &serde_json::Value) -> Install {
    from_value(json!({
        "program": "desk",
        "version": ["--version"],
        "hosts": ["desk.example", "files.example"],
        "latest": { "at": "https://desk.example/latest", "read": read, "after": "v" },
        "checksums": "https://desk.example/{version}/sums",
        "builds": [{
            "system": "linux",
            "processor": "x86_64",
            "at": "https://desk.example/{version}/desk-{version}-linux",
            "sha256": sha256
        }],
        "commands": [{ "name": "desk", "file": "desk" }]
    }))
    .unwrap()
}

/// An empty folder of one test.
fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("downloads").join(name);

    let _ = fs::remove_dir_all(&folder);

    fs::create_dir_all(&folder).unwrap();
    folder
}

fn file(folder: &Path, bytes: &[u8]) -> File {
    let mut file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(folder.join("a"))
        .unwrap();

    file.write_all(bytes).unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    file
}

#[test]
fn a_release_of_github_says_the_checksum_of_each_file() {
    let install = install(&json!("text"), &json!("release"));
    let build = build_for(&install, System::Linux, Processor::X86_64).unwrap();
    let sum = "0".repeat(64);

    let asset = |name: &str, digest: serde_json::Value| json!({ "name": name, "digest": digest });
    let own = asset("desk-1.4.0-linux", json!(format!("sha256:{sum}")));
    let other = asset("desk-1.4.0-macos", json!(format!("sha256:{}", "1".repeat(64))));

    let found = |said: &serde_json::Value| {
        let hosts = Hosts::with(&[("https://desk.example/1.4.0/sums", says(&said.to_string()))]);

        Downloads::new(&install, &hosts).sha256("1.4.0", build).map_err(|error| error.to_string())
    };

    assert_eq!(found(&json!({ "assets": [other, own] })), Ok(sum.clone()));

    for wrong in [
        json!({ "message": "Not here" }),
        json!({ "assets": [other] }),
        json!({ "assets": [own, own] }),
        json!({ "assets": [asset("desk-1.4.0-linux", json!(null))] }),
        json!({ "assets": [asset("desk-1.4.0-linux", json!(sum))] }),
        json!({ "assets": [asset("desk-1.4.0-linux", json!(format!("sha512:{sum}")))] }),
        json!({ "assets": [asset("desk-1.4.0-linux", json!("sha256:0"))] }),
    ] {
        let why = found(&wrong).unwrap_err();

        assert!(why.contains("names no checksum for version 1.4.0"), "{wrong}: {why}");
    }
}

#[test]
fn the_newest_version_is_read_as_the_plugin_says() {
    let newest = |read, page| {
        let install = install(&read, &json!("listed"));
        let hosts = Hosts::with(&[("https://desk.example/latest", page)]);
        let found = Downloads::new(&install, &hosts).newest().map_err(|error| error.to_string());

        assert_eq!(*hosts.asked.borrow(), ["https://desk.example/latest"]);
        found
    };

    let unclear = "`desk.example` does not say which version is the newest, as its plugin expects. A newer plugin can help";

    assert_eq!(newest(json!("text"), says("v1.4.0\n")), Ok("1.4.0".to_owned()));

    assert_eq!(
        newest(json!({ "json": ["release", "tag"] }), says(r#"{"release":{"tag":"v1.4.0-rc.1"}}"#)),
        Ok("1.4.0-rc.1".to_owned())
    );

    // The address belongs to nobody that the plugin names, and is only read.

    assert_eq!(
        newest(json!("redirect"), Page::LeadsTo("https://other.example/tag/v1.4.0".to_owned())),
        Ok("1.4.0".to_owned())
    );

    for (read, page) in [
        (json!("text"), says("<html>Not here</html>")),
        (json!("text"), says("1.4.0")),
        (json!("text"), says("v1.4.0/../9.9.9")),
        (json!({ "json": ["tag"] }), says(r#"{"tag":14}"#)),
        (json!({ "json": ["tag"] }), says("v1.4.0")),
        (json!("redirect"), says("v1.4.0")),
        (json!("redirect"), Page::LeadsTo("https://desk.example/login".to_owned())),
    ] {
        assert_eq!(newest(read.clone(), page), Err(unclear.to_owned()), "{read}");
    }

    assert_eq!(
        newest(json!("text"), Page::Fails(503)),
        Err("`desk.example` answered with 503. Try again later".to_owned())
    );
}

#[test]
fn a_checksum_is_of_exactly_that_file() {
    let (one, other) = ("a".repeat(64), "b".repeat(64));

    let sum = |sha256, page| {
        let install = install(&json!("text"), &sha256);
        let hosts = Hosts::with(&[("https://desk.example/1.4.0/sums", page)]);

        Downloads::new(&install, &hosts)
            .sha256("1.4.0", &install.builds[0])
            .map_err(|error| error.to_string())
    };

    let unproven = "`desk.example` names no checksum for version 1.4.0, as its plugin expects. A newer plugin can help";

    let list = format!("{other}  desk-1.4.0-linux.sig\n{one} *desk-1.4.0-linux\n{other}  desk\n");

    assert_eq!(sum(json!("listed"), says(&list)), Ok(one.clone()));

    let way = json!({ "json": ["linux", "{version}"] });
    let tree = |found: &str| says(&json!({ "linux": { "1.4.0": found } }).to_string());

    assert_eq!(sum(way.clone(), tree(&one.to_uppercase())), Ok(one.clone()));
    assert_eq!(sum(way, tree("sha1")), Err(unproven.to_owned()));

    for list in [
        String::new(),
        format!("{other}  other/desk-1.4.0-linux"),
        format!("{}  desk-1.4.0-linux", &one[1..]),
        format!("{one}  desk-1.4.0-linux\n{other}  desk-1.4.0-linux"),
    ] {
        assert_eq!(sum(json!("listed"), says(&list)), Err(unproven.to_owned()), "{list}");
    }

    assert_eq!(
        sum(json!("listed"), Page::Fails(404)),
        Err("`desk.example` has no version 1.4.0. Look for one that is there, or write `\"latest\"`"
            .to_owned())
    );
}

#[test]
fn a_program_is_only_good_when_its_checksum_is() {
    let folder = folder("checksum");
    let install = install(&json!("text"), &json!("listed"));
    let at = "https://desk.example/1.4.0/desk-1.4.0-linux";

    let fetch = |pages: &[(&str, Page)], wanted: &str| {
        let hosts = Hosts::with(pages);
        let mut heard = Vec::new();

        let fetched = Downloads::new(&install, &hosts).fetch(
            "1.4.0",
            &install.builds[0],
            wanted,
            &mut file(&folder, b""),
            &mut |done, all| heard.push((done, all)),
        );

        (fetched.map_err(|error| error.to_string()), heard, hosts.asked.into_inner())
    };

    let sum = checksum(b"desk");
    let there = "https://files.example/x?key=1";

    let sent_on = fetch(&[(at, Page::LeadsTo(there.to_owned())), (there, says("desk"))], &sum);

    assert_eq!(sent_on, (Ok(()), vec![(4, Some(4))], vec![at.to_owned(), there.to_owned()]));
    assert_eq!(fs::read(folder.join("a")).unwrap(), b"desk");

    let broken = "the download from `desk.example` does not have the SHA-256 that its release names. Try again, and tell its vendor if it stays so";

    assert_eq!(fetch(&[(at, says("desk!"))], &sum).0, Err(broken.to_owned()));

    // Nobody asks a host that the plugin does not name, and nobody goes back to one that hides nothing.
    for (to, name) in [
        ("https://other.example/desk", "other.example"),
        ("http://files.example/desk", "files.example"),
        ("https://files.example:8443/desk", "files.example:8443"),
        ("https://files.example@other.example/desk", "files.example@other.example"),
        ("https://other.example\\@files.example/desk", "other.example"),
    ] {
        let (fetched, _, asked) =
            fetch(&[(at, Page::LeadsTo(to.to_owned())), (to, says("desk"))], &sum);

        let why = format!(
            "`desk.example` sends this on to `{name}`, which its plugin does not name, so Keela does not go there"
        );

        assert_eq!((fetched, asked), (Err(why), vec![at.to_owned()]), "{to}");
    }

    let around = fetch(&[(at, Page::LeadsTo(at.to_owned()))], &sum);

    assert_eq!(around.0, Err("`desk.example` sends this on again and again".to_owned()));
    assert_eq!(around.2.len(), 6);
}

#[test]
fn each_computer_gets_its_own_build() {
    let install = install(&json!("text"), &json!("listed"));
    let has = |system, processor| build_for(&install, system, processor).is_some();

    assert!(has(System::Linux, Processor::X86_64));
    assert!(!has(System::LinuxMusl, Processor::X86_64));
    assert!(!has(System::Linux, Processor::Aarch64));
}

/// A packed folder with these entries: its path, its kind, its mode, and what is in it.
fn tar(entries: &[(&str, EntryType, u32, &str)]) -> Vec<u8> {
    let mut whole = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));

    for (path, kind, mode, text) in entries {
        let mut header = Header::new_gnu();

        // The library does not write a path that leads out of the archive, so the test does.
        header.as_gnu_mut().unwrap().name[..path.len()].copy_from_slice(path.as_bytes());
        header.set_entry_type(*kind);
        header.set_mode(*mode);
        header.set_size(text.len() as u64);

        if matches!(kind, EntryType::Symlink | EntryType::Link) {
            header.set_link_name("/etc/passwd").unwrap();
        }

        header.set_cksum();
        whole.append(&header, text.as_bytes()).unwrap();
    }

    whole.into_inner().unwrap().finish().unwrap()
}

fn zipped(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut whole = ZipWriter::new(Cursor::new(Vec::new()));

    for (path, text) in entries {
        whole.start_file(*path, SimpleFileOptions::default().unix_permissions(0o755)).unwrap();
        whole.write_all(text.as_bytes()).unwrap();
    }

    whole.finish().unwrap().into_inner()
}

const FILE: EntryType = EntryType::Regular;

#[test]
fn an_archive_opens_into_its_folder() {
    let packed = tar(&[
        ("desk-1/", EntryType::Directory, 0o755, ""),
        ("desk-1/bin/desk", FILE, 0o755, "desk"),
        ("desk-1/README.md", FILE, 0o644, "Read me"),
        ("other", FILE, 0o644, "Not mine"),
    ]);

    let zip = zipped(&[("desk-1/bin/desk", "desk"), ("desk-1/README.md", "Read me")]);

    for (kind, bytes, name) in [(Archive::TarGz, &packed, "tar"), (Archive::Zip, &zip, "zip")] {
        let folder = folder(&format!("opens-{name}"));
        let into = folder.join("into");

        open_into(&file(&folder, bytes), kind, Some("desk-1"), &into).unwrap();

        assert_eq!(fs::read_to_string(into.join("bin/desk")).unwrap(), "desk");
        assert_eq!(fs::read_to_string(into.join("README.md")).unwrap(), "Read me");
        assert!(!into.join("other").exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            let mode = |path| into.join(path).metadata().unwrap().permissions().mode() & 0o111;

            assert_ne!(mode("bin/desk"), 0, "{name}");

            if kind == Archive::TarGz {
                assert_eq!(mode("README.md"), 0);
            }
        }

        let nothing = open_into(&file(&folder, bytes), kind, Some("desk-2"), &folder.join("none"));

        assert_eq!(
            nothing.unwrap_err().to_string(),
            "the archive has nothing in the folder `desk-2`, as its plugin expects. A newer plugin can help"
        );
    }
}

#[test]
fn nothing_leaves_the_folder_of_an_archive() {
    let outside = "the archive has a path that leads out of it or that some systems do not know, so Keela does not open it";
    let strange = "the archive has something that is neither a file nor a folder, such as a link, so Keela does not open it";
    let twice = "the archive has a file twice, so nobody can say which one counts";

    let tars = [
        (tar(&[("../desk", FILE, 0o755, "x")]), outside),
        (tar(&[("/desk", FILE, 0o755, "x")]), outside),
        (tar(&[("a/../../desk", FILE, 0o755, "x")]), outside),
        (tar(&[("a\\..\\desk", FILE, 0o755, "x")]), outside),
        (tar(&[("c:desk", FILE, 0o755, "x")]), outside),
        (tar(&[("nul", FILE, 0o755, "x")]), outside),
        (tar(&[("desk", EntryType::Symlink, 0o777, "")]), strange),
        (tar(&[("desk", EntryType::Link, 0o777, "")]), strange),
        (tar(&[("desk", EntryType::Fifo, 0o777, "")]), strange),
        (tar(&[("desk", FILE, 0o755, "x"), ("DESK", FILE, 0o755, "y")]), twice),
    ];

    let zips = [(zipped(&[("../desk", "x")]), outside), (zipped(&[("a", "x"), ("A", "y")]), twice)];

    let all = tars
        .iter()
        .map(|(bytes, why)| (Archive::TarGz, bytes, why))
        .chain(zips.iter().map(|(bytes, why)| (Archive::Zip, bytes, why)));

    for (index, (kind, bytes, why)) in all.enumerate() {
        let folder = folder(&format!("leaves-{index}"));
        let into = folder.join("deep/into");

        let opened = open_into(&file(&folder, bytes), kind, None, &into);

        assert_eq!(opened.unwrap_err().to_string(), *why, "{index}");
        assert!(!folder.join("deep/desk").exists() && !folder.join("desk").exists());
    }

    let folder = folder("damaged");
    let whole = tar(&[("desk", FILE, 0o755, "desk")]);

    for (kind, bytes) in [
        (Archive::TarGz, &whole[..whole.len() / 2]),
        (Archive::TarGz, &b"desk"[..]),
        (Archive::Zip, &b"desk"[..]),
    ] {
        let opened = open_into(&file(&folder, bytes), kind, None, &folder.join("into"));

        assert!(opened.unwrap_err().to_string().starts_with("the archive is damaged: "));
    }
}

/// Some vendors name the folder after the version, and others change their mind.
#[test]
fn the_only_folder_of_an_archive_can_have_any_name() {
    let several = "the archive has not everything in one folder, as its plugin expects. A newer plugin can help";

    let one = [
        tar(&[
            ("desk-1/", EntryType::Directory, 0o755, ""),
            ("desk-1/bin/desk", FILE, 0o755, "desk"),
        ]),
        tar(&[("desk/bin/desk", FILE, 0o755, "desk")]),
    ];

    for (index, bytes) in one.iter().enumerate() {
        let folder = folder(&format!("only-{index}"));
        let into = folder.join("into");

        open_into(&file(&folder, bytes), Archive::TarGz, Some(ONLY), &into).unwrap();

        assert_eq!(fs::read_to_string(into.join("bin/desk")).unwrap(), "desk");
    }

    let more = [
        tar(&[("desk-1/bin/desk", FILE, 0o755, "x"), ("desk-2/bin/desk", FILE, 0o755, "y")]),
        tar(&[("desk-1/bin/desk", FILE, 0o755, "x"), ("README.md", FILE, 0o644, "y")]),
        tar(&[("desk", FILE, 0o755, "x")]),
    ];

    for (index, bytes) in more.iter().enumerate() {
        let folder = folder(&format!("several-{index}"));

        let opened =
            open_into(&file(&folder, bytes), Archive::TarGz, Some(ONLY), &folder.join("into"));

        assert_eq!(opened.unwrap_err().to_string(), several, "{index}");
    }
}
