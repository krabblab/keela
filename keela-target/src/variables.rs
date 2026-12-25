//! The variables of the environment that a program can get by their names.

use std::collections::HashSet;

use crate::commands::looks_secret;
use crate::names::is_variable;

/// How the variables begin that Keela sets itself.
const FOR_KEELA: &str = "KEELA_";

/// How many variables a program can have, and how long a name is. Whoever installs it reads all of them.
const MOST_VARIABLES: usize = 10;
const LONGEST_VARIABLE: usize = 60;

/// How the variables begin with which somebody makes a program load or run something else: those of the system, and those
/// of the languages in which such programs and their tools are written. No list has all of them, so people see the names, too.
const LOADING_GROUPS: [&str; 24] = [
    "LD_",
    "DYLD_",
    "_RLD",
    "GCONV_",
    "GLIBC_",
    "MALLOC_",
    "BASH_",
    "NODE_",
    "NPM_CONFIG_",
    "BUN_",
    "DENO_",
    "ELECTRON_",
    "PYTHON",
    "PERL",
    "RUBY",
    "GEM_",
    "BUNDLE_",
    "JAVA_",
    "JDK_JAVA_",
    "LUA_",
    "PHP",
    "DOTNET_",
    "CORECLR_",
    "GIT_",
];

/// The same for whole names.
const LOADING: [&str; 38] = [
    "PATH",
    "PATHEXT",
    "COMSPEC",
    "SHELL",
    "HOME",
    "USERPROFILE",
    "SYSTEMROOT",
    "WINDIR",
    "ENV",
    "IFS",
    "CDPATH",
    "PS4",
    "PROMPT_COMMAND",
    "SHELLOPTS",
    "BASHOPTS",
    "ZDOTDIR",
    "FPATH",
    "LOCPATH",
    "NLSPATH",
    "TERMINFO",
    "OPENSSL_CONF",
    "OPENSSL_ENGINES",
    "OPENSSL_MODULES",
    "GTK_MODULES",
    "GTK_PATH",
    "GIO_MODULE_DIR",
    "QT_PLUGIN_PATH",
    "_JAVA_OPTIONS",
    "CLASSPATH",
    "PSMODULEPATH",
    "EDITOR",
    "VISUAL",
    "PAGER",
    "BROWSER",
    "LESSOPEN",
    "LESSCLOSE",
    "SSH_ASKPASS",
    "SUDO_ASKPASS",
];

/// What is wrong with the names of the variables that something gets from the environment.
pub(crate) fn mistakes_in_variables(variables: &[String]) -> Vec<String> {
    let loading = variables.iter().filter(|name| is_loading(name));

    let mut found: Vec<_> = loading
        .map(|name| {
            format!("its program cannot get the variable {name}, because that one can make a program run something else")
        })
        .collect();

    let mut seen = HashSet::new();

    // What does not look like a name could be the secret itself, so nothing is repeated.
    let is_wrong = |name: &String| {
        let is_plain = is_variable(name)
            && name.len() <= LONGEST_VARIABLE
            && !name.contains(|letter: char| letter.is_ascii_lowercase())
            && !name.starts_with(FOR_KEELA)
            && !looks_secret(name);

        !is_plain || !seen.insert(name.clone())
    };

    if variables.len() > MOST_VARIABLES || variables.iter().any(is_wrong) {
        found.push(format!(
            "the variables that its program needs are at most {MOST_VARIABLES} names in capital letters, each once, \
             with at most {LONGEST_VARIABLE} letters and without `{FOR_KEELA}` before them"
        ));
    }

    found
}

/// Whether a variable changes what a program loads or starts.
fn is_loading(name: &str) -> bool {
    LOADING.contains(&name) || LOADING_GROUPS.iter().any(|group| name.starts_with(group))
}
