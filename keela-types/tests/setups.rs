//! The chapter on setups lists every field and every word that the checker knows.

use keela_types::{BlockField, Kind, PERMISSIONS, WORDS, Words, fields_of, permission_fields};

const CHAPTER: &str = include_str!("../../keela-handbook/language/setups.md");

fn table(fields: &[BlockField]) -> String {
    let mut table = String::from("| Field | Takes | What It Is For |\n| --- | --- | --- |\n");

    for field in fields {
        let needed = if field.is_needed { ", always there" } else { "" };

        table += &format!("| `{}` | `{}`{needed} | {} |\n", field.name, (field.of)(), field.note);
    }

    table
}

fn words() -> String {
    let mut table = String::from("| Word | Is A | Means |\n| --- | --- | --- |\n");

    for (of, name, note) in WORDS {
        let of: Words = of;

        table += &format!("| `{name}` | `{}` | {note} |\n", of.type_name());
    }

    table
}

#[test]
fn the_chapter_shows_every_field_and_word() {
    let mut wanted = vec![("words".to_owned(), words())];

    for kind in Kind::ALL {
        wanted.push((format!("fields: {}", kind.word()), table(fields_of(kind))));
    }

    let blocks = PERMISSIONS.map(|(name, note)| format!("| `{name}` | {note} |\n")).concat();
    let blocks = format!("| Block | Says |\n| --- | --- |\n{blocks}");

    wanted.push((
        "fields: permissions".to_owned(),
        format!("{blocks}\n{}", table(permission_fields())),
    ));

    for (mark, table) in wanted {
        let whole = format!("<!-- {mark} -->\n\n{table}");

        assert!(CHAPTER.contains(&whole), "the chapter needs this:\n\n{whole}");
    }
}
