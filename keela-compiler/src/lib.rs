//! Compilation of checked Keela programs to WebAssembly, and from there to native code.
//!
//! Takes only what `keela-types` accepted, so it never reports a mistake in someone's source.

use wasmtime::Engine;

#[derive(Debug, thiserror::Error)]
#[error("Keela produced code it could not compile. Please report this: {0:#}")]
pub struct CompileError(wasmtime::Error);

/// Compiles WebAssembly to native code for this system, ready for `keela_host::pack`.
pub fn native(wasm: &[u8]) -> Result<Vec<u8>, CompileError> {
    engine().map_err(CompileError)?.precompile_module(wasm).map_err(CompileError)
}

fn engine() -> wasmtime::Result<Engine> {
    let mut config = keela_host::config();

    // Naming the target, even this one, keeps the features of this processor out of the program,
    // which would otherwise refuse to run on an older one.
    config.target(&target_lexicon::HOST.to_string())?;

    Engine::new(&config)
}

#[cfg(test)]
mod tests {
    use std::hash::{DefaultHasher, Hash, Hasher};

    use super::*;

    /// Everything that decides whether native code from one engine loads into another.
    fn compatibility(engine: &Engine) -> u64 {
        let mut hasher = DefaultHasher::new();

        engine.precompile_compatibility_hash().hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn a_program_does_not_depend_on_the_processor_that_built_it() {
        let inferred = Engine::new(&keela_host::config()).unwrap();

        // Both processors that Keela supports have optional features on every current machine, so
        // equal settings would mean that this one's leaked into the program.

        assert_ne!(compatibility(&engine().unwrap()), compatibility(&inferred));
    }

    #[test]
    fn the_same_program_always_gives_the_same_native_code() {
        let wasm = wat::parse_str(include_str!("../examples/hello.wat")).unwrap();

        assert_eq!(native(&wasm).unwrap(), native(&wasm).unwrap());
    }

    #[test]
    fn code_it_cannot_compile_asks_for_a_report_and_gives_the_reason() {
        let error = native(b"\0asm wrong").unwrap_err().to_string();

        assert!(error.starts_with("Keela produced code it could not compile."), "{error}");
        assert!(error.contains("version"), "{error}");
    }
}
