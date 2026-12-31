//! What is wrong with a setup, and what a target leaves out of it.

use keela_target::{
    Block, Description, Limits, Verified, only_for, targets_of, verify, verify_for,
};

use serde_json::{Value, from_value, json};

fn targets() -> Vec<Description> {
    let desk = include_str!("targets/desk.json");
    let phone = include_str!("targets/phone.json");

    [desk, phone].map(|target| serde_json::from_str(target).unwrap()).to_vec()
}

fn texts(texts: &[&str]) -> Value {
    json!({ "list": texts.iter().map(|text| json!({ "text": text })).collect::<Vec<_>>() })
}

fn text(text: &str) -> Value {
    json!({ "text": text })
}

fn block(kind: &str, name: &str, fields: &[(&str, Value)]) -> Value {
    let fields = fields.iter().map(|(name, value)| json!({ "name": name, "value": value }));

    json!({ "kind": kind, "name": name, "fields": fields.collect::<Vec<_>>() })
}

fn inside(block: Value) -> Value {
    json!({ "block": block })
}

fn list(blocks: &[Value]) -> Value {
    json!({ "list": blocks.iter().cloned().map(inside).collect::<Vec<_>>() })
}

fn verified(blocks: &[Value]) -> Verified {
    let blocks: Vec<Block> =
        blocks.iter().map(|block| from_value(block.clone()).unwrap()).collect();

    verify(&blocks, &targets())
}

fn messages(blocks: &[Value]) -> Vec<String> {
    verified(blocks).mistakes.into_iter().map(|mistake| mistake.message).collect()
}

fn hook(fields: &[(&str, Value)]) -> Value {
    let mut all = vec![("on", text("finish")), ("run", text("true"))];

    all.retain(|(name, _)| !fields.iter().any(|(given, _)| given == name));
    all.extend(fields.iter().cloned());

    block("hook", "h", &all)
}

fn skill(files: &[&str]) -> Value {
    let files: Vec<_> = files.iter().map(|path| json!([path, { "text": "" }])).collect();

    block(
        "skill",
        "s",
        &[
            ("description", text("d")),
            ("instructions", text("i")),
            ("files", json!({ "map": files })),
        ],
    )
}

fn server(fields: &[(&str, Value)]) -> Vec<String> {
    messages(&[block("mcp", "m", fields)])
}

#[test]
fn a_setup_that_works_has_no_mistakes() {
    let setup = block(
        "setup",
        "mine",
        &[
            ("targets", texts(&["desk"])),
            ("tools", texts(&["read"])),
            ("hooks", list(&[hook(&[("on", text("after_tool")), ("tools", texts(&["edit"]))])])),
            ("skills", list(&[skill(&["scripts/check.sh", ".hidden", "with space.md"])])),
            ("deny", inside(block("deny", "", &[("read", texts(&[".env"]))]))),
        ],
    );

    let parsed: Block = from_value(setup.clone()).unwrap();

    assert_eq!(targets_of(&parsed), ["desk"]);
    assert_eq!(verified(&[setup]), Verified::default());
}

#[test]
fn the_word_of_a_skill_becomes_a_name_that_every_agent_takes() {
    for (word, name) in [
        ("release_notes", "release-notes"),
        ("releaseNotes", "releasenotes"),
        ("release__notes_", "release-notes"),
        ("releases", "releases"),
    ] {
        assert_eq!(keela_target::name_for("skill", word), name);
        assert_eq!(keela_target::name_for("agent", word), word);
    }
}

#[test]
fn a_name_has_to_work_as_a_file_everywhere() {
    for name in ["", "a b", "-a", "a/b", "nul", "COM1", "lpt9", "\u{e9}", &"a".repeat(65)] {
        assert_eq!(messages(&[block("agent", name, &[])]).len(), 1, "{name:?}");
    }

    for name in ["a", "Reviewer-2", "com10", "console", &"a".repeat(64)] {
        assert_eq!(messages(&[block("agent", name, &[])]), [""; 0], "{name:?}");
    }
}

#[test]
fn two_blocks_share_a_name_only_when_they_are_the_same() {
    let plain = block("agent", "a", &[("model", text("m"))]);

    let other = block("agent", "A", &[("model", text("n"))]);
    let skill = block("skill", "a", &[("description", text("d")), ("instructions", text("i"))]);

    assert_eq!(messages(&[plain.clone(), plain.clone(), skill]), [""; 0]);
    assert_eq!(messages(&[plain, other]), ["there is another agent with the name `a`"]);
}

#[test]
fn a_file_of_a_skill_stays_in_its_folder() {
    for path in [
        "/a",
        "../a",
        "a/..",
        "a//b",
        "a/",
        "",
        "a\\b",
        "c:a",
        "con .txt",
        "conin$",
        "Lpt1.txt",
        "a.",
        " a",
        "a\nb",
        "\u{e9}",
        "a\u{202e}b",
    ] {
        assert_eq!(
            messages(&[skill(&[path])]),
            [format!("{path:?} is no file inside of the skill")]
        );
    }

    for paths in [["A", "a"], ["x", "x/y"], ["X", "x/y/z"]] {
        let found = messages(&[skill(&[paths[0], "x-b", "x.a", paths[1]])]);

        assert!(found[0].ends_with("cannot both be there"), "{found:?}");
    }
}

#[test]
fn a_server_is_in_one_place_and_gets_what_fits_there() {
    let run = ("run", texts(&["a"]));

    let url = ("url", text("https://a.example/mcp"));
    let map = |key: &str, value: Value| json!({ "map": [[key, value]] });

    assert_eq!(server(&[]), ["nothing says where the server `m` is"]);

    assert_eq!(
        server(&[run.clone(), url.clone()]),
        ["the server `m` has both a command and an address"]
    );

    assert_eq!(server(&[("run", texts(&[" "]))]), ["this runs nothing"]);
    assert_eq!(server(&[("run", texts(&[]))]), ["this runs nothing"]);

    for address in ["", "a.example", "javascript:x", "https://", "https:///a", "https://a b"] {
        assert_eq!(server(&[("url", text(address))]), ["this is no address of a server"]);
    }

    assert_eq!(
        server(&[run.clone(), ("headers", map("A", text("1")))]),
        ["a server that starts here gets no headers"]
    );

    assert_eq!(
        server(&[url.clone(), ("environment", map("A", text("1")))]),
        ["a server elsewhere gets no environment"]
    );

    assert_eq!(server(&[run, ("environment", map("1A", text("")))]), ["\"1A\" is no name here"]);

    assert_eq!(
        server(&[url.clone(), ("headers", map("A:", text("")))]),
        ["\"A:\" is no name here"]
    );

    let secret = |text: &str| json!({ "secret": [{ "text": text }, { "secret": "KEY" }] });

    assert_eq!(
        server(&[url.clone(), ("headers", map("A", secret("a\r\nB: ")))]),
        ["the value of \"A\" has more than one line"]
    );

    assert_eq!(
        server(&[url.clone(), ("headers", map("Authorization", secret("Bearer ")))]),
        [""; 0]
    );

    let twice = json!({ "map": [["A", { "text": "1" }], ["a", { "text": "2" }]] });

    assert_eq!(server(&[url, ("headers", twice)]), ["the header \"a\" is there twice"]);
}

#[test]
fn a_hook_chooses_tools_only_when_one_is_used() {
    let tools = ("tools", texts(&["edit"]));

    assert_eq!(messages(&[hook(&[("on", text("before_tool")), tools.clone()])]), [""; 0]);

    assert_eq!(
        messages(&[hook(&[tools])]),
        ["this hook does not run because of a tool, so it cannot choose one"]
    );

    assert_eq!(messages(&[hook(&[("run", text(" "))])]), ["this runs nothing"]);
}

#[test]
fn an_option_takes_only_what_its_target_knows() {
    let agent = |color: &str| {
        block("agent", "a", &[("desk", inside(block("desk", "", &[("color", text(color))])))])
    };

    assert_eq!(messages(&[agent("red")]), [""; 0]);

    let found = verified(&[agent("pink")]).mistakes;

    assert_eq!(found[0].message, "`color` cannot be \"pink\"");
    assert_eq!(found[0].help, "Write \"red\", \"green\" or \"blue\"");
}

fn left_out(found: &Verified) -> Vec<(&str, &str)> {
    found.omitted.iter().map(|omission| (&*omission.target, &*omission.what)).collect()
}

#[test]
fn what_a_target_lacks_is_left_out_and_named() {
    let agent = block(
        "agent",
        "a",
        &[
            ("targets", texts(&["desk", "phone"])),
            ("tools", texts(&["read", "edit"])),
            ("hooks", list(&[hook(&[])])),
        ],
    );

    let found = verified(&[agent]);

    assert_eq!(found.mistakes, []);

    assert_eq!(
        left_out(&found),
        [("phone", "`edit` in `tools` of the agent `a`"), ("phone", "`hooks` of the agent `a`")]
    );
}

/// Half of one would do nothing, or something else than it says.
#[test]
fn a_block_that_would_not_work_is_left_out_as_a_whole() {
    let mut less = targets().remove(0);

    less.features.retain(|feature| feature.of != "mcp" || feature.field != "url");

    for feature in &mut less.features {
        match (feature.of.as_str(), feature.field.as_str()) {
            ("hook", "on") => feature.words = Some(vec!["after_tool".to_owned()]),
            ("hook", "tools") => feature.words = Some(vec!["edit".to_owned()]),

            _ => {}
        }
    }

    let one = |field, block| (field, list(&[block]));
    let chat = channel("chat", &[("platform", text("pigeon"))]);
    let after = |tools| hook(&[("on", text("after_tool")), ("tools", texts(tools))]);

    for (parts, what) in [
        (vec![one("hooks", hook(&[]))], vec!["the hook `h`, which needs `finish` in `on`"]),
        (vec![one("hooks", after(&["edit", "read"]))], vec!["`read` in `tools` of the hook `h`"]),
        (
            vec![one("hooks", after(&["read"]))],
            vec!["the hook `h`, which has no tool left to run for"],
        ),
        (
            vec![one("mcp", block("mcp", "m", &[("url", text("https://a.example"))]))],
            vec!["the mcp `m`, which needs `url`"],
        ),
        // Nobody would hear what comes of the schedule.
        (
            vec![
                one("channels", chat.clone()),
                one("schedules", schedule(&[one("channels", chat), ("to", text("1"))])),
            ],
            vec![
                "the channel `chat`, which needs `pigeon` in `platform`",
                "the schedule `s`, whose channel `chat` is not there",
            ],
        ),
    ] {
        let setup: Block = from_value(block("setup", "home", &parts)).unwrap();

        let found = verify_for(std::slice::from_ref(&setup), &less, &[]);
        let told: Vec<_> = left_out(&found).into_iter().map(|(_, what)| what).collect();

        assert_eq!(found.mistakes, []);
        assert_eq!(told, what);

        let is_whole = what[0].starts_with('`');

        // What the plugin gets is what the person heard.
        for field in &only_for(&[setup], &less)[0].fields {
            assert_eq!(field.value == keela_target::Value::List(Vec::new()), !is_whole, "{told:?}");
        }
    }
}

/// More would be possible without one of them, and nobody would see it.
#[test]
fn a_limit_is_never_left_out() {
    let on_phone = ("targets", texts(&["phone"]));
    let deny = inside(block("deny", "", &[("read", texts(&[".env"]))]));

    let found = verified(&[
        block("setup", "mine", &[on_phone.clone(), ("tools", texts(&["read"]))]),
        block("agent", "a", &[on_phone, ("deny", deny)]),
    ]);

    let messages: Vec<_> = found.mistakes.iter().map(|mistake| &*mistake.message).collect();

    assert_eq!(found.omitted, []);

    assert_eq!(
        messages,
        ["Phone cannot hold this setup to `tools`", "Phone cannot hold this agent to `deny.read`"]
    );
}

#[test]
fn what_is_inside_goes_to_the_same_targets() {
    let around = |inner: &[&str]| {
        let inner = block("agent", "a", &[("targets", texts(inner))]);

        block("setup", "mine", &[("targets", texts(&["desk"])), ("agents", list(&[inner]))])
    };

    assert_eq!(messages(&[around(&["phone", "desk"])]), [""; 0]);
    assert_eq!(messages(&[around(&["phone"])]), ["the agent `a` is not for Desk, but `mine` is"]);
}

fn channel(name: &str, fields: &[(&str, Value)]) -> Value {
    let mut all = vec![("platform", text("telegram")), ("people", texts(&["1"]))];

    all.retain(|(name, _)| !fields.iter().any(|(given, _)| given == name));
    all.extend(fields.iter().cloned());

    block("channel", name, &all)
}

fn schedule(fields: &[(&str, Value)]) -> Value {
    let mut all = vec![("cron", text("0 8 * * *")), ("instructions", text("i"))];

    all.retain(|(name, _)| !fields.iter().any(|(given, _)| given == name));
    all.extend(fields.iter().cloned());

    block("schedule", "s", &all)
}

fn home(target: &str, channels: &[Value], schedules: &[Value]) -> Vec<String> {
    let mut fields = vec![("targets", texts(&[target])), ("channels", list(channels))];

    if !schedules.is_empty() {
        fields.push(("schedules", list(schedules)));
    }

    messages(&[block("setup", "home", &fields)])
}

#[test]
fn a_channel_answers_only_who_is_named() {
    assert_eq!(home("desk", &[channel("c", &[])], &[]), [""; 0]);

    for nobody in [
        texts(&[]),
        texts(&["*"]),
        texts(&["1,2"]),
        texts(&["1 2"]),
        texts(&[""]),
        texts(&["${ALL}"]),
    ] {
        assert_eq!(home("desk", &[channel("c", &[("people", nobody.clone())])], &[]).len(), 1);

        // One that is right does not hide one that is not.
        let both = channel("c", &[("groups", nobody.clone())]);
        let is_empty = nobody == texts(&[]);

        assert_eq!(home("desk", &[both], &[]).len(), usize::from(!is_empty));
    }
}

#[test]
fn a_token_stands_nowhere_in_a_setup() {
    let with = |token: Value| home("desk", &[channel("c", &[("token", token)])], &[]);

    assert_eq!(with(json!({ "secret": [{ "secret": "A" }] })), [""; 0]);
    assert_eq!(with(text("abc")), ["a token is a secret and nothing else"]);

    assert_eq!(
        with(json!({ "secret": [{ "text": "abc" }] })),
        ["a token is a secret and nothing else"]
    );
}

/// Without any of these, somebody could get an answer who should have none, or be remembered.
#[test]
fn what_holds_a_channel_back_is_never_left_out() {
    let mut less = targets().remove(0);

    less.features.retain(|feature| feature.of != "channel" || feature.field == "platform");

    less.features.retain(|feature| feature.field != "memory");

    let left_out = |name: &str, value: Value| {
        let home = match name {
            "memory" => block("setup", "home", &[("memory", value)]),

            name => {
                let one = block("channel", "c", &[("platform", text("telegram")), (name, value)]);

                block("setup", "home", &[("channels", list(&[one]))])
            }
        };

        let found = verify_for(&[from_value(home).unwrap()], &less, &[]);

        found.mistakes.iter().all(|mistake| !mistake.message.contains("cannot hold this"))
    };

    for (name, value, may_go) in [
        ("people", texts(&["1"]), false),
        ("groups", texts(&["1"]), false),
        ("mention", json!({ "bool": true }), false),
        ("mention", json!({ "bool": false }), true),
        ("memory", json!({ "bool": false }), false),
        ("memory", json!({ "bool": true }), true),
    ] {
        assert_eq!(left_out(name, value.clone()), may_go, "{name} {value}");
    }
}

#[test]
fn a_schedule_has_a_time_that_exists() {
    let with = |name: &str, value: &str| home("desk", &[], &[schedule(&[(name, text(value))])]);

    for cron in ["0 0 31 2 1", "0 0 29 2 *", "* * * * *", "*/15 0-6 1,15 12 7", "0-30/10 8 * * 1-5"]
    {
        assert_eq!(with("cron", cron), [""; 0], "{cron}");
    }

    for cron in [
        "",
        "0 8 * *",
        "0 8 * * * *",
        "60 8 * * *",
        "0 24 * * *",
        "0 8 0 * *",
        "0 8 * 13 *",
        "0 8 * * 8",
        "5-1 8 * * *",
        "*/0 8 * * *",
        "5/2 8 * * *",
        "0 8 * * mon",
        "0  8 * *",
        "+1 8 * * *",
        "1, 8 * * *",
        "0 8 * * *\nx",
        "@daily",
        "0 0 31 2 *",
        "0 0 31 4,6 *",
        "99999999999 8 * * *",
    ] {
        assert_eq!(with("cron", cron), ["this is no time at which something can begin"], "{cron}");
    }

    for zone in ["UTC", "Europe/Rome", "America/Argentina/Buenos_Aires", "Etc/GMT+3"] {
        assert_eq!(with("timezone", zone), [""; 0], "{zone}");
    }

    for zone in ["", "rome", "Europe/", "Europe/Rome x", "../etc", "Europe//Rome"] {
        assert_eq!(with("timezone", zone), ["this cannot be the name of a time zone"], "{zone}");
    }
}

#[test]
fn a_schedule_answers_only_where_the_setup_is() {
    let (family, work) = (channel("family", &[]), channel("work", &[]));

    let both = [family.clone(), work.clone()];

    let to = |channels: &[Value]| schedule(&[("channels", list(channels)), ("to", text("1"))]);

    let nobody = ["an answer goes to one person or group on one channel"];

    assert_eq!(home("desk", &both, &[to(&both[..1])]), [""; 0]);
    assert_eq!(home("desk", &both, &[to(&both)]), nobody);
    assert_eq!(home("desk", &both, &[to(&[])]), nobody);
    assert_eq!(home("desk", &both, &[schedule(&[("to", text("1"))])]), nobody);
    assert_eq!(home("desk", &both, &[schedule(&[("channels", list(&both[..1]))])]), nobody);
    assert_eq!(home("desk", &[family], &[to(&[work])]), ["the setup `home` has no channel `work`"]);

    // Nobody hears an answer without being named.
    let other = schedule(&[("channels", list(&both[..1])), ("to", text("2"))]);

    assert_eq!(home("desk", &both, &[other]), ["the channel `family` does not name this one"]);
}

#[test]
fn a_target_says_which_chats_it_has() {
    let chat = channel("c", &[("platform", text("pigeon"))]);

    let told = |target: &str, chat: Value| {
        let fields = [("targets", texts(&[target])), ("channels", list(&[chat]))];
        let found = verified(&[block("setup", "home", &fields)]);

        assert_eq!(found.mistakes, []);

        found.omitted[0].what.clone()
    };

    assert_eq!(told("desk", chat), "the channel `c`, which needs `pigeon` in `platform`");
    assert_eq!(told("phone", channel("c", &[])), "`channels` of the setup `home`");
}

/// Without a channel, the answer stays with the target, so nobody hears more than before.
#[test]
fn a_target_that_answers_nowhere_can_still_have_the_schedule() {
    let mut less = targets().remove(0);

    less.features.retain(|feature| {
        feature.of != "schedule" || !matches!(feature.field.as_str(), "channels" | "to")
    });

    let one = schedule(&[("channels", list(&[channel("family", &[])])), ("to", text("1"))]);

    let home = block(
        "setup",
        "home",
        &[("channels", list(&[channel("family", &[])])), ("schedules", list(&[one]))],
    );

    let found = verify_for(&[from_value(home).unwrap()], &less, &[]);

    assert_eq!(found.mistakes.len(), 0, "{:?}", found.mistakes);
    assert_eq!(found.omitted.len(), 2);
}

/// Somebody who moves a setup could trust a limit that the new target does not read.
#[test]
fn a_limit_that_another_target_does_not_read_is_named() {
    let words = |words: &[&str]| Limits::Words(words.iter().map(ToString::to_string).collect());

    let mut all = targets();

    for (at, name, limits) in [
        (0, "color", words(&["red"])),
        (0, "turns", Limits::NotEmpty),
        (1, "rules", words(&["deny"])),
        (1, "silent", words(&["true"])),
        (1, "never", Limits::NotEmpty),
        (1, "only", Limits::Any),
    ] {
        if at == 1 {
            let takes = if name == "silent" { json!("bool") } else { json!("text_list") };

            let option =
                json!({ "of": "agent", "name": name, "takes": takes, "note": "For a test" });

            all[1].options.push(from_value(option).unwrap());
        }

        let option = all[at].options.iter_mut().find(|option| option.name == name).unwrap();

        option.limits = Some(limits);

        assert_eq!(all[at].mistakes(), [""; 0]);
    }

    let lost = |to: usize, options: &[(&str, &[(&str, Value)])]| -> Vec<String> {
        let options: Vec<_> =
            options.iter().map(|(of, fields)| (*of, inside(block(of, "", fields)))).collect();

        let agent = block("agent", "a", &options);
        let found = verify_for(&[from_value(agent).unwrap()], &all[to], &all);

        assert_eq!(found.mistakes, []);

        found.omitted.into_iter().map(|one| one.what).collect()
    };

    let limit = |name: &str| format!("`{name}` of the agent `a`, which is a limit");
    let no = json!({ "bool": false });
    let yes = json!({ "bool": true });
    let turns = json!({ "int": 5 });

    let red = [("color", text("red")), ("turns", turns)];

    assert_eq!(lost(1, &[("desk", &red)]), [limit("desk.color"), limit("desk.turns")]);
    assert_eq!(lost(0, &[("desk", &red)]), [""; 0]);
    assert_eq!(lost(1, &[("desk", &[("color", text("blue"))])]), [""; 0]);

    // By its first word, and not by a part of it.
    let rules = |rule: &str| [("rules", texts(&["allow a", rule]))];

    assert_eq!(lost(0, &[("phone", &rules("deny edit *"))]), [limit("phone.rules")]);
    assert_eq!(lost(0, &[("phone", &rules("denying"))]), [""; 0]);
    assert_eq!(lost(0, &[("phone", &[("silent", no)])]), [""; 0]);

    // Without any of the only tools, it has none. Without any of those that it never gets, it has all.

    assert_eq!(lost(0, &[("phone", &[("only", texts(&[]))])]), [limit("phone.only")]);
    assert_eq!(lost(0, &[("phone", &[("never", texts(&[]))])]), [""; 0]);

    // The same without one target that somebody chose.
    let options = inside(block("desk", "", &red));
    let both = block("agent", "a", &[("targets", texts(&["desk", "phone"])), ("desk", options)]);
    let found = verify(&[from_value(both).unwrap()], &all).omitted;

    let found: Vec<_> = found.iter().map(|one| (one.target.as_str(), &one.what)).collect();

    assert_eq!(found, [("phone", &limit("desk.color")), ("phone", &limit("desk.turns"))]);

    // Somebody who wrote a limit for both has thought of it.

    assert_eq!(lost(1, &[("desk", &red), ("phone", &[("silent", yes)])]), [""; 0]);
}

/// A guard that loses one of its tools does not watch that one any more.
#[test]
fn a_guard_that_loses_a_tool_says_that_it_is_one() {
    let mut less = targets().remove(0);

    for feature in &mut less.features {
        if (feature.of.as_str(), feature.field.as_str()) == ("hook", "tools") {
            feature.words = Some(vec!["edit".to_owned()]);
        }
    }

    let lost = |on| {
        let guard = hook(&[("on", text(on)), ("tools", texts(&["edit", "read"]))]);
        let agent = from_value(block("agent", "a", &[("hooks", list(&[guard]))])).unwrap();
        let found = verify_for(&[agent], &less, &[]);

        assert_eq!(found.mistakes, []);

        found.omitted.into_iter().map(|one| one.what).collect::<Vec<_>>()
    };

    assert_eq!(lost("before_tool"), ["`read` in `tools` of the hook `h` (it can stop a tool)"]);
    assert_eq!(lost("after_tool"), ["`read` in `tools` of the hook `h`"]);
}

/// Nobody could see that it is gone, because it has nothing to point at but itself.
#[test]
fn a_block_without_fields_is_named_as_well() {
    let mut desk = targets().remove(0);

    desk.features.retain(|feature| !feature.of.starts_with("agent"));

    let agent = from_value(block("agent", "a", &[("targets", texts(&["desk"]))])).unwrap();
    let found = verify_for(std::slice::from_ref(&agent), &desk, &[]);

    assert!(
        found
            .omitted
            .iter()
            .any(|one| one.what == "the agent `a`, because it takes no block of this kind")
    );

    assert_eq!(only_for(&[agent], &desk), []);
}

/// An agent that stands alone has no field that could name it.
#[test]
fn a_block_of_an_unknown_kind_stays_away_as_a_whole() {
    let mut desk = targets().remove(0);

    desk.features.retain(|feature| !feature.of.starts_with("agent"));

    let agent = from_value(block("agent", "a", &[("description", text("b"))])).unwrap();
    let blocks = [agent];
    let found = verify_for(&blocks, &desk, &[]);
    let what: Vec<_> = found.omitted.iter().map(|one| one.what.as_str()).collect();

    assert_eq!(found.mistakes, []);
    assert_eq!(what, ["the agent `a`, because it takes no block of this kind"]);
    assert_eq!(only_for(&blocks, &desk), []);
}

/// A shorter list of what an agent must not do lets it do more.
#[test]
fn a_ban_never_loses_a_single_word() {
    let mut desk = targets().remove(0);

    desk.features.retain(|feature| feature.of != "agent.deny");

    desk.features.push(
        from_value(json!({ "of": "agent.deny", "field": "read", "words": ["keys"] })).unwrap(),
    );

    let deny = |word: &str| {
        let deny = inside(block("deny", "", &[("read", texts(&["keys", word]))]));
        let agent = block("agent", "a", &[("deny", deny)]);

        verify_for(&[from_value(agent).unwrap()], &desk, &[])
    };

    assert_eq!(deny("keys").mistakes, []);

    let found = deny(".env");

    assert_eq!(found.omitted, []);
    assert_eq!(found.mistakes.len(), 1);
    assert_eq!(found.mistakes[0].message, "Desk cannot hold this agent to `deny.read`");
}

/// A word of a setup stands between quotes in a line of Keela.
#[test]
fn a_word_can_neither_end_its_quotes_nor_fill_the_screen() {
    let mut less = targets().remove(0);

    for feature in &mut less.features {
        if (feature.of.as_str(), feature.field.as_str()) == ("agent", "tools") {
            feature.words = Some(vec!["read".to_owned()]);
        }
    }

    let lost = |word: &str| {
        let agent = from_value(block("agent", "a", &[("tools", texts(&["read", word]))])).unwrap();
        let found = verify_for(&[agent], &less, &[]);

        found.omitted.into_iter().map(|one| one.what).collect::<Vec<_>>()
    };

    assert_eq!(lost("a`b"), ["`a'b` in `tools` of the agent `a`"]);

    let long = format!("`{}...` in `tools` of the agent `a`", "x".repeat(60));

    assert_eq!(lost(&"x".repeat(61)), [long]);
}

/// Whoever switches has to hear that nothing says no any more.
#[test]
fn a_hook_that_can_stop_a_tool_says_so() {
    let mut desk = targets().remove(0);

    desk.features.retain(|feature| feature.field != "hooks" && feature.of != "hook");

    let lost = |on: &str| {
        let hook = block("hook", "guard", &[("on", text(on)), ("run", text("check"))]);
        let agent = block("agent", "a", &[("description", text("b")), ("hooks", list(&[hook]))]);
        let found = verify_for(&[from_value(agent).unwrap()], &desk, &[]);

        assert_eq!(found.mistakes, []);

        found.omitted.into_iter().map(|one| one.what).collect::<Vec<_>>()
    };

    assert_eq!(lost("finish"), ["`hooks` of the agent `a`"]);
    assert_eq!(lost("before_tool"), ["`hooks` of the agent `a` (one can stop a tool)"]);
}
