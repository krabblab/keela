//! What the parser makes of a file: which part belongs to which, and where each one stands.

use keela_syntax::tree::{
    Binding, Block, Body, Expression, ExpressionKind, Fallback, Field, ItemKind, Label, LambdaBody,
    Pattern, PatternKind, Piece, StatementKind, Target,
};

use keela_syntax::{MAX_HEIGHT, Parsed, Source, parse};

fn read(text: &str) -> Parsed {
    parse(&Source::new("test.keela", text).unwrap())
}

/// The value of `const x = ...`, with every part in parentheses.
fn value(text: &str) -> String {
    let parsed = read(&format!("const x = {text}"));

    assert_eq!(parsed.errors, [], "{text}");

    match &parsed.file.items[0].kind {
        ItemKind::Const(Binding { value, .. }) => show(value),
        other => panic!("{other:?}"),
    }
}

fn join(parts: impl IntoIterator<Item = String>) -> String {
    parts.into_iter().map(|part| format!(" {part}")).collect()
}

fn show(expression: &Expression) -> String {
    match &expression.kind {
        ExpressionKind::Name(text)
        | ExpressionKind::TypeName(text)
        | ExpressionKind::Number(text) => text.clone(),
        ExpressionKind::Bool(value) => value.to_string(),
        ExpressionKind::None => "none".to_owned(),
        ExpressionKind::Invalid => "invalid".to_owned(),

        ExpressionKind::Text(pieces) => {
            let pieces = pieces.iter().map(|piece| match piece {
                Piece::Text(text, _) => format!("{text:?}"),
                Piece::Value(value) => show(value),
            });

            format!("(text{})", join(pieces))
        }

        ExpressionKind::List(items) => format!("[{}]", join(items.iter().map(show)).trim()),

        ExpressionKind::Map(entries) => {
            let entries =
                entries.iter().map(|(key, value)| format!("{}={}", show(key), show(value)));

            format!("(map{})", join(entries))
        }

        ExpressionKind::Record(name, fields) => {
            format!("({}{})", name.text, join(fields.iter().map(show_field)))
        }

        ExpressionKind::Block(block) => show_block(block),
        ExpressionKind::Group(inner) => format!("(group {})", show(inner)),

        ExpressionKind::Field(inner, name) => format!("{}.{}", show(inner), name.text),

        ExpressionKind::Call(function, arguments) => {
            format!("(call {}{})", show(function), join(arguments.iter().map(show)))
        }

        ExpressionKind::Pass(inner) => format!("(pass {})", show(inner)),
        ExpressionKind::As(inner, of) => format!("(as {} {})", show(inner), of.name.text),

        ExpressionKind::With(inner, fields) => {
            format!("(with {}{})", show(inner), join(fields.iter().map(show_field)))
        }

        ExpressionKind::Unary(operator, inner) => format!("({operator:?} {})", show(inner)),

        ExpressionKind::Binary(operator, left, right) => {
            format!("({operator:?} {} {})", show(left), show(right))
        }

        ExpressionKind::Else(inner, Fallback::Value(value)) => {
            format!("(else {} {})", show(inner), show(value))
        }

        ExpressionKind::Else(inner, Fallback::Body(name, body)) => {
            let name = name.as_ref().map(|name| format!(" {}", name.text)).unwrap_or_default();

            format!("(else {}{name} {})", show(inner), show_body(body))
        }

        ExpressionKind::Lambda(parameters, body) => {
            let names: Vec<_> = parameters.iter().map(|name| name.text.as_str()).collect();

            let body = match body.as_ref() {
                LambdaBody::Value(value) => show(value),
                LambdaBody::Body(body) => show_body(body),
            };

            format!("(({}) => {body})", names.join(" "))
        }

        ExpressionKind::If(branches, last) => {
            let branches =
                branches.iter().map(|(condition, body)| show(condition) + " " + &show_body(body));

            format!("(if{}{})", join(branches), join(last.iter().map(show_body)))
        }

        ExpressionKind::Match(value, arms) => {
            let arms = arms.iter().map(|arm| {
                let patterns: Vec<_> = arm.patterns.iter().map(show_pattern).collect();

                format!("{} => {}", patterns.join("|"), show_body(&arm.body))
            });

            format!("(match {}{})", show(value), join(arms))
        }

        ExpressionKind::For(each) => {
            let kind = if each.parallel { "parallel" } else { "for" };

            format!("({kind} {} {} {})", each.item.text, show(&each.items), show_body(&each.body))
        }
    }
}

fn show_block(block: &Block) -> String {
    let label = match &block.label {
        Some(Label::Name(name)) => format!(" {}", name.text),
        Some(Label::Text(text)) => format!(" {}", show(text)),
        None => String::new(),
    };

    format!("({}{label}{})", block.kind.text, join(block.fields.iter().map(show_field)))
}

fn show_field(field: &Field) -> String {
    match field {
        Field::Value(name, value) => format!("{}={}", name.text, show(value)),
        Field::Block(block) => show_block(block),
    }
}

fn show_body(body: &Body) -> String {
    let statements: Vec<_> = body
        .statements
        .iter()
        .map(|statement| match &statement.kind {
            StatementKind::Const(binding) => {
                format!("const {} {}", binding.name.text, show(&binding.value))
            }

            StatementKind::Var(binding) => {
                format!("var {} {}", binding.name.text, show(&binding.value))
            }

            StatementKind::Assign(Target::Nothing, value) => format!("_ = {}", show(value)),

            StatementKind::Assign(Target::Path(path), value) => {
                let path: Vec<_> = path.iter().map(|name| name.text.as_str()).collect();
                format!("{} = {}", path.join("."), show(value))
            }

            StatementKind::Return(value) => {
                format!("return{}", join(value.iter().map(show)))
            }

            StatementKind::Break => "break".to_owned(),
            StatementKind::Continue => "continue".to_owned(),

            StatementKind::While(condition, body) => {
                format!("while {} {}", show(condition), show_body(body))
            }

            StatementKind::Expression(value) => show(value),
        })
        .collect();

    format!("{{{}}}", statements.join("; "))
}

fn show_pattern(pattern: &Pattern) -> String {
    match &pattern.kind {
        PatternKind::Anything => "_".to_owned(),
        PatternKind::Name(text) | PatternKind::Number(text) => text.clone(),
        PatternKind::None => "none".to_owned(),
        PatternKind::Bool(value) => value.to_string(),
        PatternKind::Text(text) => format!("{text:?}"),
        PatternKind::Value(of, name) => format!("{}.{}", of.text, name.text),
        PatternKind::Inside(name, inner) => format!("{}({})", name.text, show_pattern(inner)),
    }
}

#[test]
fn operators_hold_as_tightly_as_the_language_says() {
    for (text, wanted) in [
        ("1 + 2 * 3 - 4", "(Subtract (Add 1 (Multiply 2 3)) 4)"),
        ("8 / 4 % 3", "(Remainder (Divide 8 4) 3)"),
        ("(1 + 2) * 3", "(Multiply (group (Add 1 2)) 3)"),
        ("a or b and not c == d", "(Or a (And b (Not (Equal c d))))"),
        ("not a and b", "(And (Not a) b)"),
        ("not not a", "(Not (Not a))"),
        ("1 to n - 1", "(To 1 (Subtract n 1))"),
        ("a <= b + 1", "(LessEqual a (Add b 1))"),
        ("-a.b * --2", "(Multiply (Minus a.b) (Minus (Minus 2)))"),
        ("a + b else c or d else e", "(else (Add a b) (else (Or c d) e))"),
    ] {
        assert_eq!(value(text), wanted, "{text}");
    }
}

#[test]
fn what_follows_a_value_attaches_to_it_in_order() {
    for (text, wanted) in [
        ("a.b(1, 2)(3).c?", "(pass (call (call a.b 1 2) 3).c)"),
        ("5.usd + 2.50.usd", "(Add 5.usd 2.50.usd)"),
        ("a as Report? + b as Int", "(Add (pass (as a Report)) (as b Int))"),
        ("a with { b = 1 }.c", "(with a b=1).c"),
        ("ask(a, \"x\") as Report?", "(pass (as (call ask a (text \"x\")) Report))"),
        ("-f(1)", "(Minus (call f 1))"),
        ("a.if.with", "a.if.with"),
    ] {
        assert_eq!(value(text), wanted, "{text}");
    }
}

#[test]
fn a_program_that_asks_an_agent_learns_that_it_cannot() {
    for text in
        ["ask b \"c\" as D?", "ask \"b\" \"c\"", "ask b.c d.e(1)", "(ask b \"c\") else \"\""]
    {
        let errors = read(&format!("const a = {text}")).errors;

        let [error] = &errors[..] else { panic!("{text}: {errors:?}") };

        assert_eq!(error.message, "a program cannot hand work to an agent", "{text}");
        assert_eq!(
            error.help.as_deref(),
            Some(
                "Keela only sets agents up. Call a function of your own with parentheses, as in `ask(...)`"
            )
        );
    }

    // It is a name like every other one.
    let plain = "fn ask(ask: String) -> String { return ask }\n\nconst answer = ask(\"a\")\n";

    assert_eq!(read(plain).errors, []);
}

#[test]
fn braces_mean_what_stands_before_them() {
    for (text, wanted) in [
        ("{}", "(map)"),
        ("{ \"a\" = 1, \"b\" = {} }", "(map (text \"a\")=1 (text \"b\")=(map))"),
        ("Point { x = 1, y = 2 }", "(Point x=1 y=2)"),
        ("agent \"a-{b}\" { model = c }", "(agent (text \"a-\" b) model=c)"),
        ("agent a { codex { b = 1 } }", "(agent a (codex b=1))"),
        ("if a { b } else if c { d } else { e }", "(if a {b} c {d} {e})"),
        ("if a == Point { x = 1 } { b }", "(if (Equal a (Point x=1)) {b})"),
        ("a else error { b }", "(else a error {b})"),
        ("a else { b }", "(else a {b})"),
        ("a else Point { x = 1 }", "(else a (Point x=1))"),
        ("(a, b,) => a + b", "((a b) => (Add a b))"),
        ("(a)", "(group a)"),
        ("for a in b { c }", "(for a b {c})"),
        ("parallel for a in b { c }", "(parallel a b {c})"),
    ] {
        assert_eq!(value(text), wanted, "{text}");
    }
}

#[test]
fn a_brace_after_an_arrow_opens_a_body() {
    assert_eq!(value("a => { b }"), "((a) => {b})");

    assert_eq!(value("() => {}"), "(() => {})");
    assert_eq!(value("a => ({})"), "((a) => (group (map)))");
}

#[test]
fn a_match_keeps_its_patterns_apart() {
    for (pattern, body, wanted, inside) in [
        ("B.c or B.d", "1", "B.c|B.d", "1"),
        ("some(ok(e))", "{ 2 }", "some(ok(e))", "2"),
        ("-1", "return", "-1", "return"),
        ("\"f\"", "g = 3", "\"f\"", "g = 3"),
        ("true", "4", "true", "4"),
        ("_", "none", "_", "none"),
    ] {
        let shown = value(&format!("match a {{ {pattern} => {body} }}"));

        assert_eq!(shown, format!("(match a {wanted} => {{{inside}}})"));
    }

    assert_eq!(value("match a { b => 1, c => 2 }"), "(match a b => {1} c => {2})");
}

#[test]
fn lines_end_statements_only_where_they_can() {
    let parsed = read(
        "fn f() {
  a
  (b)
  -c
  d(
    1
    + 2,
  )
  e(if x {
    y
    -1
  })
  g
    .h
  return
  i
  while j { break }
}",
    );

    assert_eq!(parsed.errors, []);

    let ItemKind::Function(function) = &parsed.file.items[0].kind else { panic!() };

    let shown = show_body(&function.body);

    let statements = [
        "a",
        "(group b)",
        "(Minus c)",
        "(call d (Add 1 2))",
        "(call e (if x {y; (Minus 1)}))",
        "g.h",
        "return",
        "i",
        "while j {break}",
    ];

    assert_eq!(shown, format!("{{{}}}", statements.join("; ")));
}

#[test]
fn strings_keep_what_was_written_between_their_quotes() {
    for (text, wanted) in [
        (r#""""#, "(text)"),
        (r#""a\n\"\{\}\u{e9}""#, r#"(text "a\n\"{}é")"#),
        (r#""{a}{b} {"{c}"}""#, r#"(text a b " " (text c))"#),
        (r#""{ { "k" = 1 }.get("k") }""#, r#"(text (call (map (text "k")=1).get (text "k")))"#),
        (r#"r"\d{4}""#, r#"(text "\\d{4}")"#),
        ("\"\"\"\n    a\n      {b}\n\n    c\n    \"\"\"", r#"(text "a\n  " b "\n\nc")"#),
        ("\"\"\"\r\n  a\r\n  b\r\n  \"\"\"", r#"(text "a\nb")"#),
        ("r\"\"\"\n  a \"b\" \\\n  \"\"\"", r#"(text "a \"b\" \\")"#),
        ("\"\"\"\n  \"\"\"", "(text)"),
    ] {
        assert_eq!(value(text), wanted, "{text}");
    }
}

#[test]
fn a_type_may_touch_the_equal_sign_and_a_file_may_start_with_a_mark() {
    let parsed = read("\u{feff}const x: Map<String, List<Int>>= {}\r\n// Done.\r\n");

    assert_eq!(parsed.errors, []);
    assert_eq!(parsed.comments[0].end - parsed.comments[0].start, "// Done.".len());
}

#[test]
fn every_part_knows_its_place() {
    let text = "// é\nconst x = first(1) + (b)\n";

    let parsed = read(text);

    let ItemKind::Const(binding) = &parsed.file.items[0].kind else { panic!() };

    let ExpressionKind::Binary(_, left, right) = &binding.value.kind else { panic!() };

    let of = |span: keela_syntax::Span| &text[span.start..span.end];

    assert_eq!(of(parsed.comments[0]), "// é");
    assert_eq!(of(parsed.file.items[0].span), "const x = first(1) + (b)");
    assert_eq!(of(binding.name.span), "x");
    assert_eq!(of(binding.value.span), "first(1) + (b)");
    assert_eq!(of(left.span), "first(1)");
    assert_eq!(of(right.span), "(b)");
}

#[test]
fn a_mistake_leaves_the_rest_of_the_tree_whole() {
    let parsed =
        read("const a = 1 1\nconst b = [\n  1\n  2\n]\nconst c = 3\nfn d() {\n  )\n  e\n}\n");

    let names: Vec<_> = parsed
        .file
        .items
        .iter()
        .map(|item| match &item.kind {
            ItemKind::Const(binding) => binding.name.text.clone(),
            ItemKind::Function(function) => show_body(&function.body),
            other => panic!("{other:?}"),
        })
        .collect();

    assert_eq!(names, ["c", "{e}"]);
    assert_eq!(parsed.errors.len(), 3);
}

/// Windows gives a program one megabyte, and this leaves room for whoever calls the parser.
/// Without optimizations, the same code takes several times as much.
fn on_a_small_stack(run: impl FnOnce() + Send + 'static) {
    let size = if cfg!(debug_assertions) { 2048 } else { 512 };

    std::thread::Builder::new().stack_size(size * 1024).spawn(run).unwrap().join().unwrap();
}

#[test]
fn endless_nesting_ends_with_an_error() {
    on_a_small_stack(|| {
        for (open, middle, close) in [
            ("(", "1", ")"),
            ("[", "1", "]"),
            ("-", "1", ""),
            ("not ", "a", ""),
            ("f(", "1", ")"),
            ("a => ", "1", ""),
            ("a else ", "1", ""),
            ("if a { ", "1", " }"),
            ("match a { _ => ", "1", " }"),
            ("for a in b { ", "1", " }"),
            ("{ \"a\" = ", "1", " }"),
            ("B { a = ", "1", " }"),
            ("a b { ", "", " }"),
            ("\"{", "1", "}\""),
            ("", "1", " + 1"),
            ("", "a", ".b"),
            ("", "a", "?"),
            ("a + (", "1", ").b"),
        ] {
            let nested = |count: usize| {
                let text =
                    format!("const x = {}{middle}{}", open.repeat(count), close.repeat(count));

                read(&text).errors
            };

            let errors = nested(10_000);
            let refused =
                |text: &str| text.contains("too deeply") || text.contains("too many parts");

            assert!(errors.iter().any(|error| refused(&error.message)), "{open:?}: {errors:?}");
            assert_eq!(nested(15), [], "{open:?}");
        }

        // The longest chain that fits.

        assert_eq!(
            read(&format!("const x = a{}", ".b".repeat(usize::from(MAX_HEIGHT) - 1))).errors,
            []
        );

        let types = format!("const x: {}Int{} = 1", "List<".repeat(10_000), ">".repeat(10_000));

        assert!(read(&types).errors[0].message.contains("too deeply"));

        let patterns = format!("const x = match a {{ {}b", "some(".repeat(10_000));

        assert!(read(&patterns).errors.iter().any(|error| error.message.contains("too deeply")));
    });
}

#[test]
fn a_file_full_of_mistakes_stops_after_a_hundred() {
    for text in ["; ".repeat(100_000), "const a = )\n".repeat(100_000), "}\n".repeat(100_000)] {
        let errors = read(&text).errors;

        assert!((100..=101).contains(&errors.len()), "{} errors", errors.len());
    }
}

#[test]
fn a_large_file_takes_no_more_time_for_each_byte() {
    // Each of these once made the lexer look back over everything before it.
    for (name, text) in [
        ("strings on one line", format!("const x = [{}]", "\"\",".repeat(300_000))),
        ("open braces", "{\n".repeat(400_000)),
        ("open functions", "fn a() {\n".repeat(100_000)),
        (
            "long strings",
            format!("const x = [\n{}]", "\"\"\"\n\u{c}\"\"\"\n\"\"\",\n".repeat(80_000)),
        ),
        ("braces in a string", format!("const x = \"{{{}", "{".repeat(400_000))),
        ("types", "const x:A<B>=1\n".repeat(80_000)),
        ("parentheses", "(".repeat(200_000) + &"\nreturn".repeat(200_000)),
        ("interpolations", format!("const x = \"{}\"", "{a}".repeat(150_000))),
    ] {
        let started = std::time::Instant::now();

        read(&text);

        // It takes well under a second, and took minutes.

        assert!(started.elapsed().as_secs() < 20, "{name}");
    }
}

#[test]
fn a_file_with_too_much_code_is_refused() {
    // The limit is met by a word, by a piece of a string, and before a brace inside of one.
    for text in [
        "a ".repeat(600_000),
        format!("const x = [-a,{}]", "\"abc\",".repeat(125_100)),
        format!("{}\"{{\n{}", "a\n".repeat(499_997), "a\n".repeat(1_000_000)),
    ] {
        let errors = read(&text).errors;

        let last = errors.last().map(|error| error.message.as_str());

        // Nothing is said about what comes after the limit.

        assert_eq!(last, Some("this file holds too much code"), "{errors:?}");
        assert!(errors.len() <= 2, "{errors:?}");
    }
}

#[test]
fn any_mix_of_words_and_symbols_is_read_without_a_panic() {
    let words = [
        "fn", "f", "(", ")", "{", "}", "[", "]", "=", "=>", "->", ":", ",", ".", "?", "\n", "\n",
        "Report", "agent", "\"a\"", "\"", "\"{", "}\"", "\"\"\"\n", "r\"", "if", "else", "match",
        "for", "in", "ask", "as", "with", "not", "to", "-", "<", ">", ">=", "1", "2.5", "_", "|",
        "return", "const", "var", "use", "pub", "record", "enum", "é", "'", ";", "#", "//", "\\",
    ];

    // A fixed start makes a failure repeat.
    let mut state = 1_u64;

    for _ in 0..30_000 {
        let mut text = String::new();

        for _ in 0..24 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);

            text += words[(state >> 33) as usize % words.len()];

            if state >> 63 == 0 {
                text.push(' ');
            }
        }

        let parsed = read(&text);

        for error in &parsed.errors {
            assert!(text.get(error.span.start..error.span.end).is_some(), "{text:?}: {error:?}");
        }
    }
}

#[test]
fn a_forgotten_parenthesis_ends_with_its_block() {
    let text = "agent a {\n  tools = [\n    read\n}\n\nagent b { c = 1 }\nconst y = 2";
    let parsed = read(text);

    assert_eq!(parsed.errors.len(), 1, "{:?}", parsed.errors);
    assert_eq!(parsed.file.items.len(), 3);

    let parsed = read("fn a() {\n  print(\n}\n\nfn b() {}");

    assert_eq!(parsed.errors.len(), 1, "{:?}", parsed.errors);
}

#[test]
fn a_name_is_short_enough_to_repeat_in_every_error() {
    let longest = "a".repeat(100);

    assert_eq!(read(&format!("const {longest} = 1")).errors, []);

    let long = read(&format!("const {longest}a = 1"));

    assert_eq!(long.errors.len(), 1);
    assert_eq!(long.errors[0].message, "a name has at most 100 letters, and this one has 101");

    let foreign = read(&format!("const {} = 1", "é".repeat(1_000_000)));

    assert!(foreign.errors[0].message.len() < 300);
}
