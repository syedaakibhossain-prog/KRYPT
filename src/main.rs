use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

use kryptc::project::{self, KryptManifest};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_usage() {
    eprintln!("Krypt Compiler & Package Runner (kryptc v{})", VERSION);
    eprintln!();
    eprintln!("Usage:");
    eprintln!("  kryptc init [name]                  Create a new Krypt project with krypt.toml");
    eprintln!(
        "  kryptc lock                         Write the local dependency graph to krypt.lock"
    );
    eprintln!(
        "  kryptc tree                         Show resolved packages and their dependencies"
    );
    eprintln!("  kryptc check [file.kr]              Type-check and borrow-check (defaults to krypt.toml)");
    eprintln!("  kryptc emit-c [file.kr] [-o out.c]  Compile Krypt source to C99");
    eprintln!("  kryptc build [file.kr] [-o out]     Compile to a native binary via gcc");
    eprintln!("  kryptc run [file.kr]                Compile and immediately execute");
    eprintln!("  kryptc test [file.kr]               Compile and run @test functions");
    eprintln!("  kryptc fmt [file.kr] [--check]      Format Krypt source files");
    eprintln!("  kryptc lsp                          Start Language Server Protocol over stdio");
    eprintln!();
    eprintln!("Options:");
    eprintln!(
        "  --locked                            Require a matching krypt.lock for compilation"
    );
    eprintln!("  -h, --help                          Print help");
    eprintln!("  -V, --version                       Print version");
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        process::exit(1);
    }

    let cmd = args[0].as_str();
    if cmd == "--help" || cmd == "-h" {
        print_usage();
        return;
    }
    if cmd == "--version" || cmd == "-V" {
        println!("kryptc {}", VERSION);
        return;
    }

    if cmd == "init" {
        let dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let (target_dir, proj_name) = if let Some(name) = args.get(1) {
            (
                dir.join(name),
                dir.join(name)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("krypt_app")
                    .to_string(),
            )
        } else {
            let fallback = dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("krypt_app")
                .to_string();
            (dir, fallback)
        };
        if let Err(e) = project::init_project(&target_dir, &proj_name) {
            eprintln!("error: {}", e);
            process::exit(1);
        }
        println!(
            "Initialized Krypt project '{}' at {}",
            proj_name,
            target_dir.display()
        );
        return;
    }

    if cmd == "lsp" {
        if let Err(e) = kryptc::lsp::run_stdio() {
            eprintln!("error: lsp failed: {}", e);
            process::exit(1);
        }
        return;
    }

    if cmd == "fmt" {
        run_fmt(&args[1..]);
        return;
    }

    if matches!(cmd, "lock" | "tree") {
        if args.len() != 1 {
            fail("lock and tree take no arguments");
        }
        let cwd = env::current_dir().unwrap_or_else(|e| fail(e));
        let (dir, manifest) =
            manifest_at(&cwd).unwrap_or_else(|| package_error("cannot find krypt.toml"));
        if !dir.join(&manifest.entry).is_file() {
            package_error(format!("missing project entry '{}'", manifest.entry));
        }
        let graph = project::Packages::resolve(&dir, manifest).unwrap_or_else(|e| package_error(e));
        if cmd == "tree" {
            print!("{}", graph.lock_text());
        } else {
            let path = dir.join("krypt.lock");
            fs::write(&path, graph.lock_text()).unwrap_or_else(|e| fail(e));
            println!("Wrote {}", path.display());
        }
        return;
    }
    let (input_path, manifest_opt, out_flag) = resolve_target_and_output(&args[1..]);
    if args[1..].iter().any(|a| a == "--locked") {
        let file = input_path.canonicalize().unwrap_or_else(|e| fail(e));
        let (dir, m) = manifest_at(file.parent().unwrap())
            .unwrap_or_else(|| package_error("--locked requires krypt.toml"));
        project::Packages::resolve(&dir, m)
            .and_then(|p| p.verify_lock(&dir))
            .unwrap_or_else(|e| package_error(e));
    }

    match cmd {
        "check" => {
            if let Err(msg) = kryptc::check_file(&input_path) {
                eprint!("{}", msg);
                process::exit(1);
            }
            println!("OK: {} passed type and borrow checks", input_path.display());
        }
        "emit-c" => {
            let (loaded, c_code) = match kryptc::compile_file_to_c(&input_path) {
                Ok(res) => res,
                Err(msg) => {
                    eprint!("{}", msg);
                    process::exit(1);
                }
            };
            if let Some(out_path) = out_flag {
                protect_sources(&out_path, &loaded);
                if let Err(e) = fs::write(&out_path, &c_code) {
                    eprintln!("error: failed to write '{}': {}", out_path.display(), e);
                    process::exit(1);
                }
            } else {
                print!("{}", c_code);
            }
        }
        "build" => {
            let out = match kryptc::compile_file_to_c_full(&input_path) {
                Ok(res) => res,
                Err(msg) => {
                    eprint!("{}", msg);
                    process::exit(1);
                }
            };
            let exe_path = out_flag.unwrap_or_else(|| {
                if let Some(m) = &manifest_opt {
                    PathBuf::from(format!("{}{}", m.name, exe_suffix()))
                } else {
                    default_exe_path(&input_path)
                }
            });
            protect_sources(&exe_path, &out.loaded);
            build_native(
                &out.c_code,
                &exe_path,
                manifest_opt.as_ref(),
                out.needs_math,
                out.needs_threads,
            );
            println!("Built {}", exe_path.display());
        }
        "run" => {
            let out = match kryptc::compile_file_to_c_full(&input_path) {
                Ok(res) => res,
                Err(msg) => {
                    eprint!("{}", msg);
                    process::exit(1);
                }
            };
            run_temp_c(
                &out.c_code,
                manifest_opt.as_ref(),
                out.needs_math,
                out.needs_threads,
            );
        }
        "test" => {
            let out = match kryptc::compile_file_to_c_tests_full(&input_path) {
                Ok(res) => res,
                Err(msg) => {
                    eprint!("{}", msg);
                    process::exit(1);
                }
            };
            run_temp_c(
                &out.c_code,
                manifest_opt.as_ref(),
                out.needs_math,
                out.needs_threads,
            );
        }
        other => {
            eprintln!("error: unknown command '{}'", other);
            print_usage();
            process::exit(1);
        }
    }
}

fn fail(message: impl std::fmt::Display) -> ! {
    eprintln!("error: {message}");
    process::exit(1)
}

fn package_error(message: impl std::fmt::Display) -> ! {
    fail(format!("{message} [K0401]"))
}

fn manifest_at(dir: &Path) -> Option<(PathBuf, KryptManifest)> {
    project::find_manifest(dir).unwrap_or_else(|e| package_error(e))
}

fn protect_sources(output: &Path, program: &kryptc::loader::LoadedProgram) {
    let target = match output.canonicalize() {
        Ok(path) => path,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => fail(format!("cannot resolve output '{}': {e}", output.display())),
    };
    if program.sources.files().any(|(_, file)| {
        Path::new(&file.filename)
            .canonicalize()
            .is_ok_and(|path| path == target)
    }) {
        fail(format!(
            "refusing to overwrite source file '{}'",
            output.display()
        ));
    }
}

fn resolve_target_and_output(rest: &[String]) -> (PathBuf, Option<KryptManifest>, Option<PathBuf>) {
    let mut input_file: Option<PathBuf> = None;
    let mut out_flag: Option<PathBuf> = None;
    let mut i = 0;
    while i < rest.len() {
        let arg = &rest[i];
        if arg == "--locked" {
            i += 1;
            continue;
        }
        if arg == "-o" {
            if i + 1 < rest.len() {
                out_flag = Some(PathBuf::from(&rest[i + 1]));
                i += 2;
                continue;
            } else {
                eprintln!("error: missing output path after '-o'");
                process::exit(1);
            }
        } else if !arg.starts_with('-') && input_file.is_none() {
            input_file = Some(PathBuf::from(arg));
        } else if arg.starts_with('-') {
            fail(format!("unknown flag '{arg}'"));
        } else {
            fail(format!("unexpected extra input '{arg}'"));
        }
        i += 1;
    }

    if let Some(file) = input_file {
        let abs_dir = fs::canonicalize(&file)
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let manifest = abs_dir.as_deref().and_then(manifest_at).map(|(_, m)| m);
        return (file, manifest, out_flag);
    }

    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Some((proj_root, manifest)) = manifest_at(&cwd) {
        let entry = proj_root.join(&manifest.entry);
        return (entry, Some(manifest), out_flag);
    }

    eprintln!("error: missing input file path and no 'krypt.toml' found in current directory");
    print_usage();
    process::exit(1);
}

fn collect_kr_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            if p.is_dir() {
                collect_kr_files(&p, out);
            } else if p.extension().and_then(|e| e.to_str()) == Some("kr") {
                out.push(p);
            }
        }
    }
}

fn run_fmt(rest: &[String]) {
    let mut check_only = false;
    let mut files: Vec<PathBuf> = Vec::new();
    for arg in rest {
        if arg == "--check" {
            check_only = true;
        } else if arg.starts_with('-') {
            eprintln!("error: unknown fmt flag '{}'", arg);
            process::exit(1);
        } else {
            let p = PathBuf::from(arg);
            if p.is_dir() {
                collect_kr_files(&p, &mut files);
            } else {
                files.push(p);
            }
        }
    }

    if files.is_empty() {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        if let Some((proj_root, manifest)) = manifest_at(&cwd) {
            let src_dir = proj_root.join("src");
            if src_dir.is_dir() {
                collect_kr_files(&src_dir, &mut files);
            } else {
                files.push(proj_root.join(&manifest.entry));
            }
        }
    }

    if files.is_empty() {
        eprintln!("error: no .kr files specified and no 'krypt.toml' found in current directory");
        process::exit(1);
    }

    let mut needs_fmt = false;
    for path in &files {
        let source = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: failed to read '{}': {}", path.display(), e);
                process::exit(1);
            }
        };
        let formatted = match kryptc::fmt::format_source(&source) {
            Ok(f) => f,
            Err(diag) => {
                eprint!("{}", diag.render(&path.display().to_string(), &source));
                process::exit(1);
            }
        };
        if formatted != source {
            if check_only {
                println!("needs formatting: {}", path.display());
                needs_fmt = true;
            } else if let Err(e) = fs::write(path, &formatted) {
                eprintln!("error: failed to write '{}': {}", path.display(), e);
                process::exit(1);
            } else {
                println!("Formatted {}", path.display());
            }
        }
    }

    if check_only && needs_fmt {
        process::exit(1);
    }
}

fn exe_suffix() -> &'static str {
    if cfg!(windows) {
        ".exe"
    } else {
        ""
    }
}

fn default_exe_path(input: &Path) -> PathBuf {
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("a");
    let mut out = input.with_file_name(format!("{}{}", stem, exe_suffix()));
    if out == input {
        out = input.with_file_name(format!("{}.out{}", stem, exe_suffix()));
    }
    out
}

fn run_temp_c(
    c_code: &str,
    manifest: Option<&KryptManifest>,
    needs_math: bool,
    needs_threads: bool,
) {
    let temp_exe = env::temp_dir().join(format!("krypt_run_{}{}", process::id(), exe_suffix()));
    build_native(c_code, &temp_exe, manifest, needs_math, needs_threads);
    let status = Command::new(&temp_exe).status().unwrap_or_else(|e| {
        eprintln!("error: failed to execute '{}': {}", temp_exe.display(), e);
        process::exit(1);
    });
    let _ = fs::remove_file(&temp_exe);
    if !status.success() {
        process::exit(status.code().unwrap_or(1));
    }
}

fn build_native(
    c_code: &str,
    exe_path: &Path,
    manifest: Option<&KryptManifest>,
    needs_math: bool,
    needs_threads: bool,
) {
    let temp_c = env::temp_dir().join(format!("krypt_tmp_{}.c", process::id()));
    if let Err(e) = fs::write(&temp_c, c_code) {
        eprintln!("error: failed to write temporary C file: {}", e);
        process::exit(1);
    }

    let mut cmd = Command::new("gcc");
    cmd.arg("-std=c99").arg("-O2").arg("-Wall");
    if needs_threads && !cfg!(windows) {
        cmd.arg("-pthread");
    }
    if let Some(m) = manifest {
        for flag in &m.cc_flags {
            cmd.arg(flag);
        }
    }
    cmd.arg(&temp_c).arg("-o").arg(exe_path);
    let mut has_m = false;
    if let Some(m) = manifest {
        for lib in &m.libs {
            if lib == "m" {
                has_m = true;
            }
            cmd.arg(format!("-l{}", lib));
        }
    }
    if needs_math && !has_m && !cfg!(windows) {
        cmd.arg("-lm");
    }
    if needs_threads && !cfg!(windows) {
        cmd.arg("-pthread");
    }

    let output = cmd.output();
    let _ = fs::remove_file(&temp_c);

    match output {
        Ok(res) if res.status.success() => {}
        Ok(res) => {
            eprintln!("error: gcc compilation failed:");
            eprintln!("{}", String::from_utf8_lossy(&res.stderr));
            process::exit(1);
        }
        Err(e) => {
            eprintln!("error: failed to invoke 'gcc': {}", e);
            process::exit(1);
        }
    }
}
