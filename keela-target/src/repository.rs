//! Finds a Git repository among the files of a folder.

use std::collections::BTreeSet;

/// The first of these paths that makes a folder a repository of its own.
///
/// Git runs commands that the configuration of a repository names, such as `core.fsmonitor`, also when somebody
/// only asks for its status in there. A folder does not need the name `.git` for that: a bare repository has the
/// same files without it. See <https://git-scm.com/docs/gitrepository-layout>.
pub fn repository_in<'p>(paths: impl IntoIterator<Item = &'p str>) -> Option<&'p str> {
    let paths: Vec<_> = paths.into_iter().map(|path| (path.to_ascii_lowercase(), path)).collect();

    let is_named = |path: &str| path.split(['/', '\\']).any(|name| name == ".git");

    if let Some((_, path)) = paths.iter().find(|(small, _)| is_named(small)) {
        return Some(path);
    }

    // Every file, and every folder that is around one.
    let all: BTreeSet<_> = paths
        .iter()
        .flat_map(|(small, _)| {
            small.match_indices('/').map(|(end, _)| &small[..end]).chain([small.as_str()])
        })
        .collect();

    let is_bare = |small: &str| {
        let Some(folder) = small.strip_suffix("head") else {
            return false;
        };

        let has = |name: &str| all.contains(format!("{folder}{name}").as_str());

        // The second one says that the rest is in another folder.
        (folder.is_empty() || folder.ends_with('/'))
            && (has("objects") && has("refs") || has("commondir"))
    };

    paths.iter().find(|(small, _)| is_bare(small)).map(|(_, path)| *path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_is_found_with_and_without_its_usual_name() {
        for (paths, wanted) in [
            (&["a.md", ".git/config"][..], Some(".git/config")),
            (&["x/y/.GIT"], Some("x/y/.GIT")),
            (&["a/HEAD", "a/objects/info/x", "a/refs/heads/main"], Some("a/HEAD")),
            (&["Head", "Objects/x", "refs/x"], Some("Head")),
            (&["b/HEAD", "b/commondir"], Some("b/HEAD")),
            (&["a/HEAD", "objects/x", "refs/x"], None),
            (&["a/ahead", "a/objects/x", "a/refs/x"], None),
            (&["HEAD", "refs/x"], None),
            (&[".github/a.yml", ".gitignore", "x.git/a"], None),
        ] {
            assert_eq!(repository_in(paths.iter().copied()), wanted, "{paths:?}");
        }
    }
}
