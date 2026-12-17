# KRYPT v1.0.0 stabilization report

The [language specification](SPEC.md) describes Krypt v1.0.0. The Windows runs below compared v0.9.0 with a development build of v1.0.0. These results apply to the builds tested. Repeat the checks on the exact release build before claiming platform support.

## Reproduce the comparison

Use two separate compiler executables on the same host with the same GCC on the path. Keep the v0.9.0 binary outside the candidate build directory. From the repository root, run the following with Rust, GCC and Python 3.9 or newer.

```sh
cargo fmt --check
cargo test --locked
cargo build --locked
python scripts/audit_compatibility.py /path/to/v0.9.0/kryptc target/debug/kryptc
```

On Windows, include the `.exe` suffix. To include KRYPT Vision, supply a trusted local checkout of Vision v2.0. For example, in PowerShell with the previous compiler saved under `C:\tools\krypt-0.9.0`, run the following.

```powershell
python scripts/audit_compatibility.py C:\tools\krypt-0.9.0\kryptc.exe target\debug\kryptc.exe --vision "$HOME\krypt-vision"
```

The comparison builds programs in a temporary directory. Each pair must exit successfully and produce byte-identical standard output and standard error on that host. The candidate also formats copies of the sources and verifies that a second pass would leave them unchanged.

| Options | Inputs and checks |
|---|---|
| No options | Bundled examples, the multi-file application and the locked local dependency demo. |
| `--vision PATH` | Reads the manifest, top-level `src/*.kr` files, digits training CSVs, MNIST test CSVs and four frozen tensors in `models/releases/krypt-vision-v2.0-baseline`. Checks the sources, one Adam update and frozen-model evaluation. |
| `--vision PATH --train` | Also reads the MNIST training CSVs. Trains both networks with each compiler in temporary storage and compares the logs, four checkpoint files per network and evaluation output. |

### Check the generated runtime

After building the compiler, run `python scripts/audit_runtime.py target/debug/kryptc` on Linux or macOS with a C compiler supporting AddressSanitizer and UndefinedBehaviorSanitizer. Set `CC` to select the compiler. Linux also enables leak detection.

On Windows, use an x86 or x64 Visual Studio developer shell with AddressSanitizer installed and run `python scripts/audit_runtime.py target\debug\kryptc.exe`. This script compiles the generated C with MSVC. The ordinary `kryptc build` command still uses GCC.

## Initial Windows audit

The baseline and candidate used the same Windows host with Rust 1.100.1 and MinGW GCC 6.3.0 targeting `mingw32`. Results below describe this run. They do not promise bit-identical numeric results across platforms.

| Surface | Evidence |
| --- | --- |
| Compiler and runtime | The initial run passed 120 tests, including 11 compatibility tests, 83 compiler tests, 10 foundation tests and 16 ownership tests. This count predates the separate self-append regression test. |
| Bundled programs | All 14 standalone examples, the module demo and the locked package demo produced matching output. |
| Editor and formatting | Existing LSP tests cover UTF-16 navigation and diagnostics. All 18 example sources and 14 Vision sources passed the formatter's second pass. |
| KRYPT Vision | Both compilers checked all 14 sources. The candidate also checked the formatted copies. The 1,437-sample Adam step reduced loss from 0.24496 to 0.235439. Frozen-model evaluation matched the full confusion matrix and scored 93.57% on 10,000 MNIST samples. |
| Full training | Both compilers produced identical logs, checkpoints and evaluations. Digits training loss fell from 0.24496 to 0.0448861 over 200 epochs. MNIST loss fell from 0.0920009 to 0.00390514 over 30 epochs, with 93.57% test accuracy. |
| Windows AddressSanitizer | The x86 MSVC run passed all 11 cases. The x64 run stopped when the linker could not open `case.exe` (LNK1104). The remaining x64 cases are unverified. |
| Additional local checks | A separate bubble sort produced the expected seven values in order. A channel and mutex program returned the expected sum, channel total and counter on 50 executions per compiler. These local checks are separate from the comparison script. |

## Changes from v0.9.0

- `String.push_str` supports appending a view of the same string. The regression fixture covers buffer growth, an in-place append, repeated growth and an empty string.
- `build` and `emit-c` reject an output path that resolves to the entry file or an imported source. This check compares canonical paths. Separate hard links are outside its coverage.
- Formatting no longer lets comment indentation or multiline arguments change the surrounding block. The CLI and editor formatter reject a proposed edit if the sequence of lexer tokens, including indentation, changes.
- Lexical errors include the complete unexpected Unicode character or escape. Package graph and lock verification failures report `K0401` consistently across commands.
- Compatibility tests exercise CRLF locks, stale locks across the five compilation commands, tensor records and a hand-encoded `KDENSE01` Float32 model. Loading, inference, saving and rejecting a missing terminator are covered on the host's native byte order.

## Remaining release work

1. Repeat the comparison on the final Windows, Linux and macOS builds, including optimized builds. Complete the Windows x64 sanitizer run and the Linux ownership, concurrency and native-interface sanitizer checks in CI.
2. Expand the corpus with additional independent projects, larger dependency graphs and long-running applications. Check editor interactions in real clients as well as protocol tests.
3. Review safe reference lifetimes, cleanup on exceptional paths, FFI obligations, integer overflow and evaluation order against the specification. Record any intentional incompatibility with a migration example and regression test.
4. Decide the supported platforms, persisted data portability and public compatibility guarantees before labeling a build stable.
