//! Compilation of checked Keela programs to WebAssembly, and from there to native code.
//!
//! Takes only what `keela-types` accepted, so it never reports a mistake in someone's source.

#[derive(Debug, thiserror::Error)]
#[error("Keela produced code it could not compile. Please report this: {0:#}")]
pub struct CompileError(wasmtime::Error);

/// Compiles WebAssembly to native code for this machine, ready for `keela_host::pack`.
pub fn native(wasm: &[u8]) -> Result<Vec<u8>, CompileError> {
    let engine = keela_host::engine().map_err(CompileError)?;

    engine.precompile_module(wasm).map_err(CompileError)
}

#[cfg(test)]
mod tests {
    use super::*;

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
