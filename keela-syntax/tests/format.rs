//! The layout: what changes, what stays, and that the meaning never does.

use keela_syntax::{FormatError, Source, format, parse};

#[path = "examples/mod.rs"]
mod examples;

use examples::{fences, handbook};

fn laid_out(text: &str) -> String {
    let source = Source::new("test.keela", text).unwrap();

    match format(&source) {
        Ok(text) => text,
        Err(FormatError::Mistakes(errors)) => panic!("{}: {text}", errors[0].describe(&source)),
        Err(error) => panic!("{error:?}: {text}"),
    }
}

#[track_caller]
fn check(text: &str, expected: &str) {
    let once = laid_out(text);

    assert_eq!(once, expected, "\n--- got\n{once}\n--- wanted\n{expected}");
    assert_eq!(laid_out(&once), once, "a second time changes it again");
}

/// Every example that is read without a mistake, as a whole file.
fn examples() -> Vec<(String, String)> {
    let mut paths: Vec<_> =
        std::fs::read_dir(handbook()).unwrap().map(|entry| entry.unwrap().path()).collect();

    paths.sort();
    paths.push(handbook().join("../../README.md"));

    paths
        .iter()
        .flat_map(|path| fences(path))
        .filter(|fence| fence.info.starts_with("keela"))
        .map(|fence| {
            let text = if fence.info.contains("statements") {
                let lines = fence.text.lines().map(|line| match line {
                    "" => "\n".to_owned(),
                    line => format!("  {line}\n"),
                });

                format!("fn main() {{\n{}}}\n", lines.collect::<String>())
            } else {
                fence.text
            };

            (fence.place, text)
        })
        .filter(|(_, text)| {
            parse(&Source::new("test.keela", text.as_str()).unwrap()).errors.is_empty()
        })
        .collect()
}

#[test]
fn the_specification_is_laid_out_as_the_formatter_says() {
    let wrong: Vec<_> = examples()
        .into_iter()
        // It shows that the indentation means nothing.
        .filter(|(_, text)| !text.contains("      print(name)"))
        .filter_map(|(place, text)| {
            let found = laid_out(&text);

            (found != text).then(|| format!("{place}\n{text}--- should be\n{found}"))
        })
        .collect();

    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

#[test]
fn space_and_braces_follow_one_style() {
    check(
        "use  a.b\n\n\n\nconst x   :Int=1+2 *-3\nfn main( a:Int ,b : List < String >)->Result<Int>\n{\n  if a>1\n  {\n print( \"x{ a+1 }\" )  // hi\n  }\n  else {\n x . y( [ 1,2 , 3, ] )\n }\n}",
        "use a.b

const x: Int = 1 + 2 * -3
fn main(a: Int, b: List<String>) -> Result<Int> {
  if a > 1 {
    print(\"x{a + 1}\") // hi
  } else {
    x.y([1, 2, 3])
  }
}
",
    );

    check(
        "const a:List<Int>=[]\nconst b={ \"k\"=- 1,\"l\"=not  true }\n",
        "const a: List<Int> = []\nconst b = { \"k\" = -1, \"l\" = not true }\n",
    );
}

#[test]
fn a_list_ends_its_last_line_with_a_comma_only_on_lines_of_its_own() {
    check(
        "const a = [\n1,\n2 // two\n]\nconst b = [1,\n2,]\nconst c = [\n]\n",
        "const a = [\n  1,\n  2, // two\n]\nconst b = [1,\n  2]\nconst c = [\n]\n",
    );

    // Without its comma, a field called `else` would belong to the value before.
    let text = "allow {\n  a = 1,\n  else = 2\n}\n";

    check(text, text);

    // Braces end their entries with the line.
    check("const a = {\n\"x\" = 1,\n\"y\" = 2,\n}\n", "const a = {\n  \"x\" = 1\n  \"y\" = 2\n}\n");
}

#[test]
fn a_line_that_goes_on_is_indented_once_more() {
    check(
        "fn f() {\nx = a\n.b()\n.c([\n1,\n])\nif a and\nb {\nc()\n}\ny = z()\nelse 1\n}\n",
        "fn f() {
  x = a
    .b()
    .c([
      1,
    ])
  if a and
    b {
    c()
  }
  y = z()
    else 1
}
",
    );
}

#[test]
fn a_body_closes_where_its_statement_began() {
    let text = "fn long(a: Int,
  b: Int) -> Int {
  if a > 1 and
    (c == 3 or
      d == 4) {
    go()
  } else if check(a,
    b) {
    go()
  }

  for x in list
    .filter(a) {
    go()
  }

  while not done and
    (
      x or
      y
    ) {
    go()
  }

  load(path,
    other) else {
    return 1
  }

  x = a +
    P {
      y = 1
    }
  x = load() else
    P {
      y = 1
    }
  x =
    if a {
      1
    } else {
      2
    }

  if a and
    match b {
      1 => true
      _ => false
    } {
    go()
  }

  x = load() else
    y => {
      go()
    }

  return match a
    .b() {
    1 => 2
    _ => 3
  }
}
";

    check(text, text);
}

#[test]
fn what_opens_on_a_line_that_goes_on_does_not_drift_to_the_right() {
    check(
        "const a = (a +\nb) * (c -\nd) / (e\n+ f)\n",
        "const a = (a +\n  b) * (c -\n  d) / (e\n  + f)\n",
    );

    let text = "const a = join(\"\"\"
  a {sum(
    1,
    2,
  )}
  \"\"\", \"\"\"
  b
  \"\"\", \"\"\"
  c
  \"\"\")
";

    check(text, text);
}

#[test]
fn a_brace_stays_where_joining_it_would_begin_a_record() {
    let text = "fn f() {\n  if a == Red\n  {\n    b()\n  }\n}\n";

    check(text, text);
}

#[test]
fn comments_and_single_empty_lines_stay() {
    check(
        "\n\n// one   \n\n\n\n// two\nfn f() { // open\n\n\n// first\na()\n\n// last\n\n}\n// end\n\n\n",
        "// one

// two
fn f() { // open
  // first
  a()

  // last
}
// end
",
    );

    check("", "");
    check("// alone", "// alone\n");
}

#[test]
fn strings_keep_their_characters() {
    check("const a = \"  a  {  b  }  \\n \"\n", "const a = \"  a  {b}  \\n \"\n");

    check(
        "fn f() {\nif a {\nx = \"\"\"\n  One {  b }\n\n    Two\n  \"\"\"\n}\n}\n",
        "fn f() {
  if a {
    x = \"\"\"
      One {b}

        Two
      \"\"\"
  }
}
",
    );
}

#[test]
fn line_ends_and_a_mark_at_the_start_are_made_plain() {
    check("\u{feff}fn f() {\r\n\ta()\r\n}\r\n", "fn f() {\n  a()\n}\n");

    check(
        "const a = \"\"\"\r\r\n  x\r\r\n  y\r\n  \"\"\"\n",
        "const a = \"\"\"\n  x\n  y\n  \"\"\"\n",
    );
}

#[test]
fn a_file_that_would_grow_too_large_is_left_alone() {
    let text = format!("const a = \"\"\"\n{}\"\"\"\n", "x\n".repeat(1_500_000));

    assert_eq!(format(&Source::new("test.keela", text).unwrap()), Err(FormatError::TooLarge));
}

#[test]
fn a_file_with_a_mistake_is_left_alone() {
    let source = Source::new("test.keela", "fn f( {}").unwrap();

    assert!(matches!(format(&source), Err(FormatError::Mistakes(errors)) if !errors.is_empty()));
}

/// Space means nothing between two tokens, so examples with other space come out the same.
#[test]
fn the_space_somebody_wrote_leaves_no_trace() {
    for (place, text) in examples() {
        let expected = laid_out(&text);

        if text.contains("\"\"\"") {
            continue;
        }

        let lines: String = text
            .lines()
            .enumerate()
            .map(|(index, line)| format!("{}{}  \r\n", " ".repeat(index * 7 % 11), line.trim()))
            .collect();

        assert_eq!(laid_out(&lines), expected, "{place}");
    }
}

/// Writes small programs at random, with comments and new lines between their tokens.
struct Writer {
    state: u64,
    text: String,
}

impl Writer {
    fn pick(&mut self, count: usize) -> usize {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);

        (self.state >> 33) as usize % count
    }

    fn put(&mut self, token: &str) {
        self.text += token;

        let space = self.pick(40);

        self.text += match space {
            0 | 1 => "\n",
            2 => "\n\n\n\n",
            3 => " // note\n",
            4 => "\n  // note\n\n",
            5..15 => " ",
            _ if token.ends_with(|c: char| c.is_alphanumeric()) => " ",
            _ => "",
        };
    }

    /// Writes a template, in which a word that starts with `$` stands for more code.
    fn write(&mut self, template: &str, depth: usize) {
        for word in template.split(' ') {
            match word {
                "$value" => self.value(depth),
                "$body" => self.body(depth),
                "$line" => self.text += "\n",
                word => self.put(word),
            }
        }
    }

    fn value(&mut self, depth: usize) {
        const SMALL: [&str; 8] = [
            "a",
            "1",
            "2.5",
            "\"t { } \"",
            "none",
            "true",
            "Red",
            "\"\"\"\n    x\n      y\n  \"\"\"",
        ];

        const LARGE: [&str; 24] = [
            "$value + $value",
            "$value - $value",
            "- $value",
            "not $value",
            "$value and $value",
            "$value == $value",
            "$value < $value",
            "( $value )",
            "[ $value , $value ]",
            "[ $value , $value , ]",
            "[ ]",
            "a ( $value , $value )",
            "a ( )",
            "$value . field",
            "$value . call ( $value , )",
            "$value ?",
            "$value else $value",
            "{ \"k\" = $value , \"l\" = $value }",
            "{ \"k\" = $value $line \"l\" = $value $line }",
            "P { x = $value , y = $value }",
            "a with { x = $value }",
            "fn ( x ) $body",
            "if $value $body else $body",
            "match $value { 1 => $value , _ => $value }",
        ];

        if depth == 0 {
            let small = SMALL[self.pick(SMALL.len())];

            self.put(small);
        } else if self.pick(8) == 0 {
            self.text += "\"at {";
            self.value(depth - 1);
            self.text += "} end\" ";
        } else {
            let large = LARGE[self.pick(LARGE.len())];

            self.write(large, depth - 1);
        }
    }

    fn body(&mut self, depth: usize) {
        const LINES: [&str; 8] = [
            "x = $value",
            "x : List < Map < String , Int > > = $value",
            "return $value",
            "var y = $value",
            "if $value $body",
            "for i in $value $body",
            "if $value $body else if $value $body else $body",
            "$value",
        ];

        self.put("{");

        for _ in 0..self.pick(3) {
            let line = LINES[self.pick(LINES.len())];

            self.write(line, depth.saturating_sub(1));
            self.text += "\n";
        }

        self.put("}");
    }
}

#[test]
fn no_program_changes_its_meaning() {
    let mut writer = Writer { state: 7, text: String::new() };
    let mut read = 0;

    for _ in 0..40_000 {
        writer.text = "fn f() ".to_owned();
        writer.body(3);

        let text = std::mem::take(&mut writer.text);
        let source = Source::new("test.keela", text.as_str()).unwrap();

        match format(&source) {
            Ok(once) => {
                read += 1;

                assert_eq!(laid_out(&once), once, "from {text}");
            }

            Err(FormatError::TooLarge) => panic!("this became too large: {text}"),
            Err(FormatError::Changed) => panic!("this would mean something else: {text}"),

            Err(FormatError::Mistakes(_)) => {}
        }
    }

    assert!(read > 10_000, "only {read} were programs");
}

#[test]
fn a_long_file_takes_no_more_time_for_each_byte() {
    let long = 200_000;

    let notes = "//\n".repeat(long);

    for text in [
        format!("const a = [\n{}]\n", "1, //\n".repeat(long / 4)),
        format!("const a = [\n1\n{notes},\n{notes}2\n]\n"),
        notes,
    ] {
        let start = std::time::Instant::now();

        laid_out(&text);

        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }
}
