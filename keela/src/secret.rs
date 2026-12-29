//! Notes which secret is where in a password manager, for this user alone.

use keela_host::{Vaults, printable};
use serde::Serialize;

use crate::report::Report;

/// A secret, and where its value is. The value itself is never here.
#[derive(Serialize)]
pub struct Stored {
    pub name: String,
    pub address: String,
}

/// Reads the value once, and only notes its place when there is one.
pub fn add(name: &str, address: &str) -> Report {
    let mut report = Report::new("secret add");

    match Vaults::open().and_then(|vaults| vaults.add(name, address)) {
        Err(why) => report.stop(why),

        Ok(old) => {
            let instead = old
                .filter(|old| old != address)
                .map(|old| format!(" instead of {}", printable(&old)))
                .unwrap_or_default();

            report.summary = format!(
                "It has a value there. Every setup that names `{name}` gets it from there now{instead}, unless an environment \
                 variable with that name has one."
            );

            report.secrets =
                Some(vec![Stored { name: name.to_owned(), address: address.to_owned() }]);
        }
    }

    report
}

/// Lists the places, and asks no password manager.
pub fn list() -> Report {
    let mut report = Report::new("secret list");

    match Vaults::open().and_then(|vaults| vaults.places()) {
        Err(why) => report.stop(why),

        Ok(places) => {
            if places.is_empty() {
                report.summary =
                    "No secret comes from a password manager. Add one with `keela secret add NAME PLACE`."
                        .to_owned();
            }

            let places = places.into_iter().map(|(name, address)| Stored { name, address });

            report.secrets = Some(places.collect());
        }
    }

    report
}

pub fn remove(name: &str) -> Report {
    let mut report = Report::new("secret remove");

    match Vaults::open().and_then(|vaults| vaults.remove(name)) {
        Err(why) => report.stop(why),

        Ok(Some(old)) => {
            report.summary = format!(
                "Keela does not look for `{name}` in {} any more. It is still there.",
                printable(&old)
            );
        }

        Ok(None) => report.stop(format!(
            "`{}` comes from no password manager. `keela secret list` shows those that do",
            printable(name)
        )),
    }

    report
}
