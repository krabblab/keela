//! What programs do once they are compiled.

mod support;

use std::collections::HashMap;
use std::fmt::Write;
use std::time::{Duration, Instant};

use keela_compiler::evaluate;
use keela_types::{Project, checked};
use support::{run, run_main};

#[test]
fn everything_the_language_has_runs() {
    let ran = run_main(include_str!("programs/everything.keela"));

    assert_eq!(ran.text, include_str!("programs/everything.txt"));
}

/// The host decides, whatever the checker and the command line said before. The program with everything has no
/// `ask`, because it is also built where no plugin is installed.
#[test]
fn an_agent_is_only_asked_where_everything_for_it_is_there() {
    let asks = |allow: &str| {
        let source = format!(
            "agent writer {{ targets = [desk] }}\n{allow}\nfn main() {{\n  print((ask writer \"Hello\") else error {{ error.message }})\n}}\n"
        );

        run_main(&source).text
    };

    assert_eq!(
        asks(""),
        "this program may not ask `desk`. Add it to `ask = [...]` in the `allow` of its main file\n"
    );

    assert_eq!(
        asks("allow { ask = [\"desk\"] }"),
        "`desk` is not installed here: Keela has no plugin for it\n"
    );
}

/// Checks a program as somebody does who does not trust it.
fn worked_out(source: &str) -> String {
    let files = HashMap::from([("main".to_owned(), source.to_owned())]);
    let project = Project::load(&files, "main").unwrap();
    let checked = checked(&project).unwrap();
    let problem = evaluate(&checked).unwrap();

    problem.map(|problem| project.describe(&problem)).unwrap_or_default()
}

#[test]
fn memory_stays_the_same_however_long_a_program_runs() {
    let program = |rounds: usize| {
        format!(
            "record Item {{ name: String, tags: List<String>, sizes: Map<String, Int> }}
            fn main() {{
              var last = Item {{ name = \"none\", tags = [], sizes = {{}} }}
              for number in 1 to {rounds} {{
                const sizes = last.sizes.set(\"{{number % 50}}\", number)
                last = Item {{ name = \"item {{number}}\", tags = [\"a\", last.name], sizes = sizes }}
              }}
              print(last.name)
            }}"
        )
    };

    let short = run_main(&program(60_000)).usage.unwrap().memory;
    let long = run_main(&program(300_000)).usage.unwrap().memory;

    assert!(long < 30_000_000, "{long} bytes");
    assert!(long < short * 5 / 4, "{short} bytes became {long}");
}

#[test]
fn a_program_can_use_only_what_it_may() {
    let source =
        "fn main() {\n  var all = [\"\"]\n  while true { all = all.add(\"{all.length()}\") }\n}";

    let files = HashMap::from([("main".to_owned(), source.to_owned())]);

    let text = run(&files, 20_000_000).text;

    // Which value has no room any more is chance.

    assert!(text.starts_with("main.keela:3:"), "{text}");

    assert!(
        text.ends_with(": this needs more than 20 MB of memory. Keep less at once\n"),
        "{text}"
    );
}

/// A constant that asks the same again and again, with a text of 65,536 digits at hand.
fn again(question: &str) -> String {
    format!(
        "fn work() -> Int {{
          var long = \"1\"
          for i in 1 to 16 {{ long = \"{{long}}{{long}}\" }}
          const one = [long]
          const names: Map<String, Int> = {{}}
          const named = names.set(long, 1)
          var count = 0
          for i in 1 to 100000000 {{ if {question} {{ count = count + 1 }} }}
          return count
        }}
        const a = work()"
    )
}

/// Steps end a constant, and how long they take depends on the machine. Work that nothing counts would
/// go on far longer than this, even next to a slow build that measures coverage.
const UNCOUNTED: Duration = Duration::from_mins(5);

#[test]
fn no_constant_takes_more_than_its_share() {
    let shared = "record Pair { a: Option<Pair> = none, b: Option<Pair> = none }
fn pair() -> Pair {
  var whole = Pair {}
  for round in 1 to 60 { whole = Pair { a = some(whole), b = some(whole) } }
  return whole
}
const same = pair() == pair()";

    let cases = [
        // Comparing goes through shared parts again and again.
        (shared.to_owned(), "too many steps"),
        ("const all = (1 to 9223372036854775807).map(n => n)".to_owned(), "too many steps"),
        ("const all = (1 to 100000000000).reverse()".to_owned(), "too many steps"),
        (
            "fn long() -> Int {\n  var text = \"ab\"\n  while true { text = text.replace(\"a\", text) }\n}\nconst a = long()"
                .to_owned(),
            "more than 256 MB",
        ),
        (
            "record Node { next: Option<Node> = none }\nfn deep() -> Int {\n  var node = Node {}\n  while true { node = Node { next = some(node) } }\n}\nconst a = deep()"
                .to_owned(),
            "too many values are inside",
        ),
        (
            "fn f(n: Int) -> Int { return if n == 0 { 1 } else { f(n - 1) + f(n - 1) } }\nconst a = f(100)"
                .to_owned(),
            "too many steps",
        ),
        (
            "fn f(n: Int) -> List<Int> { return parallel for i in 1 to 9 { f(n + 1).length() } }\nconst a = f(1).length()"
                .to_owned(),
            "too many functions wait",
        ),
        // What the runtime does by itself counts too.
        (again("(1 to 100000).contains(0)"), "too many steps"),
        (again("(1 to 100000).map(n => \"\").join(\"\") == \"a\""), "too many steps"),
        (again("(long.int() else 1) == 0"), "too many steps"),
        (again("named.has(\"{long}0\")"), "too many steps"),
        (again("one == [\"{long}\"]"), "too many steps"),
    ];

    for (source, wanted) in cases {
        let start = Instant::now();
        let found = worked_out(&source);
        let took = start.elapsed();

        assert!(found.contains(wanted), "{source}\nsays: {found}");
        assert!(took < UNCOUNTED, "{source}\ntook {took:?}");
    }
}

#[test]
fn source_that_becomes_very_much_code_is_refused() {
    let mut fields = String::new();

    for number in 0..5_000 {
        let _ = writeln!(fields, "field{number}: Int = 1");
    }

    let uses = "_ = Large {}\n".repeat(5_000);

    let source = format!(
        "record Large {{\n{fields}}}\nfn make() -> Int {{\n{uses}return 1\n}}\nconst a = make()"
    );

    assert!(worked_out(&source).contains("this needs more code than fits"));

    // Each of these is small, and the engine would keep an eye on all of them at each call.
    let mut texts = String::new();

    for number in 0..3_000 {
        let _ = writeln!(texts, "const text{number} = \"{{n}}\"");
    }

    let source = format!("fn many(n: Int) -> Int {{\n{texts}return 1\n}}\nconst a = many(1)");

    assert!(worked_out(&source).contains("this needs more code than fits"));

    // It would keep an eye on every variable at each loop too, whatever its type.
    let source = format!("{}const a = loops(1)", many_loops("loops", 1_500));

    assert!(worked_out(&source).contains("this needs more code than fits"));
}

#[test]
fn values_that_live_across_very_many_branches_are_refused() {
    let mut variables = String::new();
    let mut uses = String::new();

    for number in 0..3_000 {
        let _ = writeln!(variables, "const v{number} = n");
        let _ = writeln!(uses, "sum = sum % 9 + v{number}");
    }

    let branches = format!("x = {}x\n", "x and ".repeat(20)).repeat(400);

    let source = format!(
        "fn f(n: Int, b: Bool) -> Int {{\nvar x = b\n{variables}{branches}var sum = 0\n{uses}return sum\n}}\nconst a = f(1, true)"
    );

    assert!(worked_out(&source).contains("this needs more code than fits"));

    // Values that wait for the last argument of a call are as much work as variables.
    let parameters: Vec<_> = (0..49).map(|number| format!("p{number}: String")).collect();
    let loops = "while x > 9 { x = 0 }\n".repeat(8_000);

    let mut inner = format!("if n > 0 {{\n{loops}x }} else {{ 1 }}");

    for _ in 0..20 {
        inner = format!("g({}{inner})", "\"{n}\", ".repeat(49));
    }

    let source = format!(
        "fn g({}, last: Int) -> Int {{ return last }}\nfn f(n: Int) -> Int {{\nvar x = n\nreturn {inner}\n}}\nconst a = f(1)",
        parameters.join(", ")
    );

    assert!(worked_out(&source).contains("this needs more code than fits"));
}

/// A function in which so many variables live across as many loops.
fn many_loops(name: &str, count: usize) -> String {
    let mut variables = String::new();
    let mut loops = String::new();
    let mut uses = String::new();

    for number in 0..count {
        let _ = writeln!(variables, "var v{number} = n");
        let _ = writeln!(loops, "while v{number} > 9 {{ v{number} = 0 }}");
        let _ = writeln!(uses, "sum = sum % 9 + v{number} % 9");
    }

    format!("fn {name}(n: Int) -> Int {{\n{variables}{loops}var sum = 0\n{uses}return sum\n}}\n")
}

#[test]
fn many_functions_together_are_refused_when_strangers_wrote_them() {
    let one = many_loops("one", 400);

    assert_eq!(worked_out(&format!("{one}const a = one(1)")), "");

    let mut source = String::new();

    for number in 0..5 {
        source += &many_loops(&format!("f{number}"), 400);

        let _ = writeln!(source, "const a{number} = f{number}(1)");
    }

    assert!(worked_out(&source).contains("this needs more code than fits"));

    // Whoever runs a program chose to.
    let ran = run_main(&format!("{source}fn main() {{ print(\"{{a0}}\") }}"));

    assert_eq!(ran.text, "4\n");
}

#[test]
fn a_long_script_runs() {
    let mut source = "fn name(n: Int) -> String { return \"{n}\" }\nfn main() {\n".to_owned();

    for number in 0..800 {
        let _ = writeln!(source, "const text{number} = name({number})");
    }

    for number in 0..800 {
        let _ = writeln!(source, "print(\"{{text{number}}} {{text{}}}\")", 799 - number);
    }

    source += "}";

    assert!(run_main(&source).text.ends_with("799 0\n"));
}

#[test]
fn numbers_stop_at_the_ends_of_their_type() {
    let (most, least) = (i64::MAX, i64::MIN);

    let good = [
        (format!("{most} + {least}"), "-1"),
        (format!("{least} + {most}"), "-1"),
        (format!("-1 - {most}"), "-9223372036854775808"),
        (format!("{least} - {least}"), "0"),
        ("3037000499 * 3037000499".to_owned(), "9223372030926249001"),
        (format!("{least} * 1"), "-9223372036854775808"),
        (format!("1 * {least}"), "-9223372036854775808"),
        (format!("0 * {least}"), "0"),
        (format!("{least} % -1"), "0"),
        (format!("{least} / 1"), "-9223372036854775808"),
    ];

    for (calculation, wanted) in good {
        let ran = run_main(&format!("fn main() {{ print(\"{{{calculation}}}\") }}"));

        assert_eq!(ran.text, format!("{wanted}\n"), "{calculation}");
    }

    let bad = [
        format!("{most} + 1"),
        format!("{least} + -1"),
        format!("{least} - 1"),
        format!("0 - {least}"),
        "3037000500 * 3037000500".to_owned(),
        format!("{least} * -1"),
        format!("-1 * {least}"),
        format!("{least} / -1"),
    ];

    for calculation in bad {
        let ran = run_main(&format!("fn main() {{ print(\"{{{calculation}}}\") }}"));

        assert_eq!(
            ran.text,
            "main.keela:1:21: this number is too large for its type. Use smaller numbers\n",
            "{calculation}"
        );
    }
}

#[test]
fn a_decimal_is_exact_or_the_program_ends() {
    let good = [
        ("0.1 + 0.2", "0.3"),
        ("1.0 / 3.0", "0.3333333333333333333333333333"),
        ("0.00000000000002 * 0.00000000000005", "0.000000000000000000000000001"),
    ];

    for (calculation, wanted) in good {
        let ran = run_main(&format!("fn main() {{ print(\"{{{calculation}}}\") }}"));

        assert_eq!(ran.text, format!("{wanted}\n"), "{calculation}");
    }

    let bad = [
        "0.000000000000001 * 0.000000000000001",
        "8.87749642626621 + 51429193507954312.3791",
        "1000000000000000.0 * 1000000000000000.0",
        "1.0 / 100000000000000000000000000.0 / 1000.0",
    ];

    for calculation in bad {
        let ran = run_main(&format!("fn main() {{ print(\"{{{calculation}}}\") }}"));

        assert!(ran.text.contains("this Decimal needs more than 28 digits"), "{}", ran.text);
    }
}

#[test]
fn amounts_are_exact_and_show_their_unit() {
    let good = [
        ("90.seconds", "90 seconds"),
        ("1.5.minutes", "90 seconds"),
        ("60.seconds", "1 minute"),
        ("36.hours", "36 hours"),
        ("48.hours", "2 days"),
        ("0.25.seconds", "250 milliseconds"),
        ("0.0001.milliseconds", "0.0000001 seconds"),
        ("0.days", "0 seconds"),
        ("10.minutes - 11.minutes", "-1 minute"),
        ("-(2.hours)", "-2 hours"),
        ("7.minutes % 2.minutes", "1 minute"),
        ("90.minutes / 1.hours", "1.5"),
        ("3 * 20.minutes", "1 hour"),
        ("5.usd", "5.00 USD"),
        ("0.1.usd + 0.2.usd", "0.30 USD"),
        ("0.0125.usd * 3", "0.0375 USD"),
        ("10.eur / 4.0", "2.50 EUR"),
        ("(2.5.usd / 1.usd * 0.8).gbp", "2.00 GBP"),
        ("10.usd / 3 + 90.usd", "93.333333333333 USD"),
        ("10.usd / 3 * 3 == 10.usd", "false"),
        ("100.usd / 3.0 * 1.5", "50.00 USD"),
        ("(1.0 / 3.0).hours", "20 minutes"),
        ("(1.0 / 7.0).days / 1.seconds < 12343.0", "true"),
        ("1_000.tokens / 3", "333 tokens"),
        ("-(1_000.tokens) / 3", "-333 tokens"),
        ("1.tokens", "1 token"),
        ("50.tokens / 200.tokens", "0.25"),
        ("60.seconds == 1.minutes", "true"),
        ("5.usd != 5.00.usd", "false"),
        ("59.seconds < 1.minutes and 1.hours >= 60.minutes", "true"),
        ("[1.minutes, 2.minutes].contains(120.seconds)", "true"),
        ("[1.usd, 2.usd].fold(0.usd, (sum, cost) => sum + cost)", "3.00 USD"),
    ];

    for (calculation, wanted) in good {
        let ran = run_main(&format!("fn main() {{ print(\"{{{calculation}}}\") }}"));

        assert_eq!(ran.text, format!("{wanted}\n"), "{calculation}");
    }

    let bad = [
        ("5.usd / 0", "divides by zero"),
        ("5.usd / 0.usd", "divides by zero"),
        ("5.usd % 0.usd", "divides by zero"),
        ("1000000000000000.0.usd * 1000000000000000.0", "more than 28 digits"),
        ("999999999999999999999999999.0.days", "more than 28 digits"),
    ];

    for (calculation, wanted) in bad {
        let ran = run_main(&format!("fn main() {{ print(\"{{{calculation}}}\") }}"));

        assert!(ran.text.contains(wanted), "{calculation}: {}", ran.text);
    }
}

#[test]
fn an_amount_stays_one_wherever_it_goes() {
    let ran = run_main(
        "record Limits { time: Duration = 10.minutes, money: Usd }
        const usual = Limits { money = 5.usd }
        fn share(limits: Limits, parts: Int = 2) -> Usd { return limits.money / parts }
        fn main() {
          const count = 3
          const data: Any = count.minutes
          const costs = parallel for part in [1, 2] { part.usd }
          print(\"{usual.time} {share(usual)} {share(usual, 4)} {costs.last() else 0.usd}\")
          print(\"{(usual with { time = count.hours }).time}\")
          data as Int else error { print(error.message) }
        }",
    );

    assert_eq!(
        ran.text,
        "10 minutes 2.50 USD 1.25 USD 2.00 USD\n3 hours\nthis is a Duration, and an Int was expected\n"
    );
}

#[test]
fn a_return_in_a_small_function_leaves_only_that() {
    let ran = run_main(
        "fn count() -> String {
          const odd = [1, 2, 3].map(x => if x == 2 { return 5 } else { x })
          return \"end {odd.map(n => \"{n}\").join(\",\")}\"
        }
        fn main() {
          const rest = [1, 2, 3].filter(x => match x { 2 => { return false }, _ => true })
          print(\"{count()} {rest.length()}\")
        }",
    );

    assert_eq!(ran.text, "end 1,5,3 2\n");
}

#[test]
fn a_list_never_gets_into_itself_or_deeper_than_it_knows() {
    let ran = run_main(
        "record Node { kids: List<Node> = [] }
        fn main() {
          for round in 1 to 100000 {
            var all = [Node {}]
            all = all.add(Node { kids = all })
          }
          var node = Node {}
          for round in 1 to 30000 {
            const short = [Node {}]
            const long = short.add(node)
            node = Node { kids = short }
          }
          print(\"{node.kids.length()}\")
        }",
    );

    assert_eq!(ran.text, "1\n");

    // A hundred thousand circles would be far larger.
    let memory = ran.usage.unwrap().memory;

    assert!(memory < 25_000_000, "{memory} bytes");
}

#[test]
fn rounds_do_not_pay_for_what_nobody_needs_any_more() {
    let source = "fn fill(count: Int) -> Int {
          var all: List<Int> = []
          for i in 1 to count { all = all.add(i) }
          return all.length()
        }
        fn main() {
          print(\"{fill(1500000)}\")
          const all = parallel for i in 1 to 6 { fill(700000) }
          print(\"{all.length()}\")
        }";

    let files = HashMap::from([("main".to_owned(), source.to_owned())]);

    assert_eq!(run(&files, 200_000_000).text, "1500000\n6\n");
}

#[test]
fn leaving_early_from_the_middle_of_a_value_loses_nothing() {
    let ran = run_main(
        "fn first(numbers: List<Int>) -> List<Int> {
          return [1, numbers.first() else { return [] }, 3]
        }
        fn main() {
          const lists = for number in 1 to 4 {
            [number, if number == 2 { continue } else { number * 10 }]
          }
          const text = for number in 1 to 3 { \"{number}-{if number == 1 { continue } else { 0 }}\" }
          print(\"{lists.map(list => list.map(n => \"{n}\").join(\",\")).join(\" \")} {text.join(\" \")}\")
          print(\"{first([]).length()} {first([2]).map(n => \"{n}\").join(\"\")}\")
        }",
    );

    assert_eq!(ran.text, "1,10 3,30 4,40 2-0 3-0\n0 123\n");
}

#[test]
fn lists_and_records_can_be_longer_than_what_is_handed_over_at_once() {
    let numbers: Vec<_> = (0..100).map(|number| number.to_string()).collect();
    let fields: Vec<_> = (0..70).map(|number| format!("f{number}: Int = {number}")).collect();

    let ran = run_main(&format!(
        "record Wide {{ {} }}
        fn main() {{
          const all = [{}]
          const wide = Wide {{ f3 = -3 }}
          print(all.map(n => \"{{n}}\").join(\",\"))
          print(\"{{wide.f3}} {{wide.f0}} {{wide.f69}} {{wide with {{ f69 = 0 }} == wide}}\")
          print(\"{}\")
        }}",
        fields.join(", "),
        numbers.join(", "),
        "{all.length()}".repeat(40),
    ));

    assert_eq!(ran.text, format!("{}\n-3 0 69 false\n{}\n", numbers.join(","), "100".repeat(40)));
}

#[test]
fn functions_that_are_values_know_their_defaults() {
    let ran = run_main(
        "fn join(a: String, b: String = \"B\", c: String = \"C\") -> String { return \"{a}{b}{c}\" }
        fn pick(first: Bool) -> Int { return if first { 1 } else { 2 } }
        fn main() {
          const chosen = if pick(true) == 1 { join } else { join }
          print(\"{chosen(\"1\")} {chosen(\"1\", \"2\")} {chosen(\"1\", \"2\", \"3\")}\")
          print([\"x\"].map(chosen).join(\"\"))
          print([\"x\", \"y\"].fold(\"\", chosen))
        }",
    );

    assert_eq!(ran.text, "1BC 12C 123\nxBC\nxCyC\n");
}

#[test]
fn a_parallel_loop_can_be_inside_of_another_and_sees_what_is_around() {
    let ran = run_main(
        "const base = 100
        fn main() {
          const step = 10
          var name = \"n\"
          name = \"{name}!\"
          const rows = parallel for row in 1 to 20 {
            const cells = parallel for cell in 1 to 20 { base + row * step + cell }
            \"{name}{cells.fold(0, (sum, cell) => sum + cell)}\"
          }
          print(\"{rows.first() else \"\"} {rows.last() else \"\"} {rows.length()}\")
          parallel for n in [4, 0, 2] { _ = 8 / n }
        }",
    );

    assert_eq!(
        ran.text,
        "n!2410 n!6210 20\nmain.keela:11:45: this divides by zero. Look for a zero before this, with `if`\n"
    );
}
