#![no_main]

mod promises;

use std::collections::HashMap;

use keela_types::{Project, checked};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    promises::hold(text);
    compile(text);
});

/// What the checker takes becomes a program, or is too large for one. Nothing runs here, because a
/// program may take as long as it likes.
fn compile(text: &str) {
    let files = HashMap::from([("main".to_owned(), text.to_owned())]);
    let Ok(project) = Project::load(&files, "main") else { return };

    let Ok(checked) = checked(&project) else { return };

    let Some(main) = keela_compiler::main_of(&checked) else { return };

    if let Ok(compiled) = keela_compiler::compile(&checked, main)
        && let Err(error) = compiled.native()
    {
        panic!("{error}");
    }
}
