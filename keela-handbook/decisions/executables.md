# Executables Through WebAssembly

**Status:** accepted on 2026-12-22, for [issue #5](https://github.com/krabblab/keela/issues/5).

## Context

A Keela program should be one file that a person can send to someone who has nothing installed. It
must start fast enough to feel like a command, and come from any of six platforms: Linux,
macOS, and Windows, each on x86_64 and aarch64. Building it must not ask for a C compiler or a
linker, because most people do not have one.

This was the riskiest assumption of the roadmap, so it was tested before the language grew on
top of it. The limits were set in advance: under 10 MB, and under 50 ms to start.

## Decision

Keela compiles a program to WebAssembly, and Wasmtime's compiler, Cranelift, turns that into
native code. The native code goes at the end of a prebuilt runtime, followed by a short
footer that says where it starts. The runtime is Wasmtime without its compiler. When it
starts, it finds the program at the end of its own file, loads it, and runs it.

Nothing is compiled on the machine that runs the program.

## Measurements

`make footprint` builds a program that prints one line, and times 50 starts. CI runs it on every
platform and fails when a limit is broken. On `main` it also adds the results to a
[table](https://github.com/krabblab/keela/blob/measurements/footprint.csv). The first ones, at commit
`476c124` and for a program that was written and packed by hand, were:

| Platform | Size | Median Start | Slowest Start | First Start | Memory | Compile And Pack |
| --- | --- | --- | --- | --- | --- | --- |
| Linux x86_64 | 0.9 MB | 0.9 ms | 2.1 ms | 1.2 ms | 3.4 MB | 3.5 ms |
| Linux aarch64 | 1.1 MB | 0.9 ms | 2.0 ms | 1.1 ms | 3.6 MB | 2.8 ms |
| macOS x86_64 | 0.8 MB | 8.3 ms | 11.0 ms | 12.4 ms | 1.1 MB | 39.2 ms |
| macOS aarch64 | 0.8 MB | 8.2 ms | 17.4 ms | 7.7 ms | 2.3 MB | 16.7 ms |
| Windows x86_64 | 0.8 MB | 8.7 ms | 10.8 ms | 18.8 ms | 4.7 MB | 8.3 ms |
| Windows aarch64 | 0.7 MB | 14.0 ms | 15.2 ms | 25.4 ms | 5.8 MB | 8.7 ms |

Memory on Windows was the peak of the whole run. Elsewhere it was what the program held at its
first print. Building the runtime took between 21 seconds and under three minutes on these machines, but only
when Keela itself is built. A person who writes programs never waits for it.

These numbers are a floor. A real program adds its own code, a garbage collector, and the parts
of the runtime that reach the network and start other programs. The same check keeps running,
so growth shows as it happens.

## Alternatives

None of these was built. They were compared on what they would ask of the people who use them.

- **Native code from Cranelift or LLVM, without WebAssembly.** It would remove one layer, but every
  platform needs its own linker and system libraries, and a mistake in the compiler could
  damage memory. WebAssembly keeps a program inside its own memory.
- **Generated C or Rust.** It needs a full toolchain on every machine that builds a program.
- **An interpreter packed with the program.** It is the simplest to build, and slower at anything
  that computes. It stays the fallback if native code causes trouble on a platform.
- **Shipping the WebAssembly and compiling it at the start.** One file would run on every
  processor, but the compiler would travel with each program, and each start would wait for it.

## Limits

- **Signing is untested.** Windows and macOS warn about programs without a signature. A
  signature added after packing is likely to move the footer or to reject what follows the
  runtime, so signing may need the program in a section of its own.
- **Linux programs need glibc**, and one at least as new as on the machine that built the
  runtime. Release builds must use an old enough system, or musl.
- **A program that writes to a closed pipe ends with an error**, as in `program | head`. The
  runtime has to end quietly instead.
- **A program is tied to its runtime.** Native code loads only into the Wasmtime version and
  settings it was compiled for. Both always travel together, so this matters only while
  building.
- **Whoever can change the file can change what it does**, as with any executable.

## What Would Reopen This

- A real program breaks a limit, and the cause is the runtime rather than the program.
- Signed programs cannot be made to work on macOS or Windows.
- Wasmtime drops a platform or its long-term support releases.
