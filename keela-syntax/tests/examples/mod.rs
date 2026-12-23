//! Reads the examples of the language specification.

use std::path::{Path, PathBuf};

pub struct Fence {
    /// What stands after the three backticks, such as `keela fails`.
    pub info: String,
    pub text: String,
    /// Where it is, for whoever has to fix it.
    pub place: String,
    #[allow(dead_code, reason = "not every test needs it")]
    pub section: String,
}

pub fn handbook() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../keela-handbook/language")
}

pub fn fences(path: &Path) -> Vec<Fence> {
    let text = std::fs::read_to_string(path).unwrap();
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let mut found: Vec<Fence> = Vec::new();
    let mut section = String::new();
    let mut inside = false;

    for (index, line) in text.lines().enumerate() {
        if let Some(info) = line.strip_prefix("```") {
            if !inside {
                found.push(Fence {
                    info: info.to_owned(),
                    text: String::new(),
                    place: format!("{name}:{}", index + 1),
                    section: format!("{name}, {section}"),
                });
            }

            inside = !inside;
        } else if inside {
            let fence = found.last_mut().unwrap();

            fence.text += line;
            fence.text += "\n";
        } else if let Some(heading) = line.strip_prefix("## ") {
            section = heading.to_owned();
        }
    }

    found
}
