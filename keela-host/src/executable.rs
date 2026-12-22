//! The layout of a packed executable: the runtime, the program, and a footer that finds it.

use std::io::{self, Read, Seek, SeekFrom};

/// The largest program an executable holds, so a damaged footer cannot ask for all the memory.
pub const MAX_PROGRAM_BYTES: u64 = 256 * 1024 * 1024;

const MARK: [u8; 8] = *b"keela\0\0\x01";
const FOOTER_BYTES: u64 = 16;

#[derive(Debug, thiserror::Error)]
pub enum ExecutableError {
    #[error("This executable holds no program. Build it with keela build, or download it again.")]
    Empty,

    #[error("This executable is damaged. Build or download it again.")]
    Damaged,

    #[error("The program is {0} bytes, over the limit of {MAX_PROGRAM_BYTES} bytes.")]
    TooLarge(u64),

    #[error("Could not read this executable: {0}")]
    Read(#[from] io::Error),
}

/// Joins a runtime and a program into one executable.
///
/// The program goes after the end of the runtime, where every supported system ignores it when
/// it starts, so packing needs no linker and works for another system's runtime too. Signing is
/// another matter: a signature added afterwards moves or rejects what follows the runtime.
pub fn pack(runtime: &[u8], program: &[u8]) -> Result<Vec<u8>, ExecutableError> {
    let size = program.len() as u64;

    if size > MAX_PROGRAM_BYTES {
        return Err(ExecutableError::TooLarge(size));
    }

    Ok([runtime, program, &size.to_le_bytes(), &MARK].concat())
}

/// Reads the program out of a packed executable.
pub fn unpack(executable: &mut (impl Read + Seek)) -> Result<Vec<u8>, ExecutableError> {
    let end = executable.seek(SeekFrom::End(0))?;
    let start_of_footer = end.checked_sub(FOOTER_BYTES).ok_or(ExecutableError::Empty)?;
    let mut size = [0; 8];
    let mut mark = [0; 8];

    executable.seek(SeekFrom::Start(start_of_footer))?;
    executable.read_exact(&mut size)?;
    executable.read_exact(&mut mark)?;

    if mark != MARK {
        return Err(ExecutableError::Empty);
    }

    let size = u64::from_le_bytes(size);

    if size > MAX_PROGRAM_BYTES {
        return Err(ExecutableError::Damaged);
    }

    let start = start_of_footer.checked_sub(size).ok_or(ExecutableError::Damaged)?;
    let mut program = Vec::new();

    executable.seek(SeekFrom::Start(start))?;
    executable.take(size).read_to_end(&mut program)?;

    Ok(program)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn a_packed_program_comes_back_unchanged() {
        let packed = pack(b"runtime", b"program").unwrap();

        assert!(packed.starts_with(b"runtime"));
        assert_eq!(unpack(&mut Cursor::new(packed)).unwrap(), b"program");
    }

    #[test]
    fn a_runtime_alone_says_how_to_build_a_program() {
        for bytes in [&b""[..], b"short", b"a runtime without any program in it"] {
            let error = unpack(&mut Cursor::new(bytes)).unwrap_err();

            assert!(matches!(error, ExecutableError::Empty));
        }
    }

    #[test]
    fn a_footer_that_points_outside_the_file_is_damage() {
        for size in [8, u64::MAX] {
            let packed = [&b"runtime"[..], &size.to_le_bytes(), &MARK].concat();
            let error = unpack(&mut Cursor::new(packed)).unwrap_err();

            assert!(matches!(error, ExecutableError::Damaged), "{size}");
        }
    }
}
