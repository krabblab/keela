//! A made-up program that takes the file of a setup, for the tests of Keela.

mod made_up;

fn main() -> std::process::ExitCode {
    made_up::main("desk", "Desk", "DESK")
}
