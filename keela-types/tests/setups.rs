//! The chapter on setups lists every field and every word that the checker knows.

use keela_types::{BlockField, Kind, PERMISSIONS, WORDS, Words, fields_of, permission_fields};

const CHAPTER: &str = include_str!("../../keela-handbook/language/setups.md");

fn table(fields: &[BlockField]) -> String {
    let mut table = String::from("| Field | Takes | What It Is For |\n| --- | --- | --- |\n");

    for field in fields {
        let needed = if field.is_needed { ", required" } else { "" };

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

/// A plugin that names one of these fields has to be accepted, and only then.
#[test]
fn targets_know_the_same_fields() {
    let names = |fields: &'static [BlockField]| -> Vec<_> {
        fields.iter().map(|field| field.name).collect()
    };

    let here: Vec<_> =
        Kind::ALL.iter().map(|kind| (kind.word(), names(fields_of(*kind)))).collect();

    let there: Vec<_> = keela_target::FIELDS.map(|(kind, fields)| (kind, fields.to_vec())).into();

    for kind in &here {
        assert!(there.contains(kind), "{kind:?}");
    }

    assert_eq!(here.len(), there.len());
    assert_eq!(names(permission_fields()), keela_target::PERMISSION_FIELDS);

    // A setup names its targets, so none can have a name that means something else.
    let keywords: Vec<_> = keela_syntax::Keyword::ALL.iter().map(|word| word.text()).collect();

    assert_eq!(keywords, keela_target::KEYWORDS);
}
