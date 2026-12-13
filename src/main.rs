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
    eprintln!("  kryptc check [file.kr]              Type-check and borrow-check (defaults to krypt.toml)");
    eprintln!("  kryptc emit-c [file.kr] [-o out.c]  Compile Krypt source to C99");
    eprintln!("  kryptc build [file.kr] [-o out]     Compile to a native binary via gcc");
    eprintln!("  kryptc run [file.kr]                Compile and immediately execute");
    eprintln!();
    eprintln!("Options:");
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
            (dir.join(name), name.clone())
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
        println!("Initialized Krypt project '{}' at {}", proj_name, target_dir.display());
        return;
    }

    let (input_path, manifest_opt, rest_args) = resolve_target(&args[1..]);
    let out_flag = parse_output_flag(rest_args);

    match cmd {
        "check" => {
            if let Err(msg) = kryptc::check_file(&input_path) {
                eprint!("{}", msg);
                process::exit(1);
            }
            println!("OK: {} passed type and borrow checks", input_path.display());
        }
        "emit-c" => {
            let (_, c_code) = match kryptc::compile_file_to_c(&input_path) {
                Ok(res) => res,
                Err(msg) => {
                    eprint!("{}", msg);
                    process::exit(1);
                }
            };
            if let Some(out_path) = out_flag {
                if let Err(e) = fs::write(&out_path, &c_code) {
                    eprintln!("error: failed to write '{}': {}", out_path.display(), e);
                    process::exit(1);
                }
            } else {
                print!("{}", c_code);
            }
        }
        "build" => {
            let (_, c_code) = match kryptc::compile_file_to_c(&input_path) {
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
            build_native(&c_code, &exe_path, manifest_opt.as_ref());
            println!("Built {}", exe_path.display());
        }
        "run" => {
            let (_, c_code) = match kryptc::compile_file_to_c(&input_path) {
                Ok(res) => res,
                Err(msg) => {
                    eprint!("{}", msg);
                    process::exit(1);
                }
            };
            let temp_exe = env::temp_dir().join(format!(
                "krypt_run_{}{}",
                process::id(),
                exe_suffix()
            ));
            build_native(&c_code, &temp_exe, manifest_opt.as_ref());
            let status = Command::new(&temp_exe).status().unwrap_or_else(|e| {
                eprintln!("error: failed to execute '{}': {}", temp_exe.display(), e);
                process::exit(1);
            });
            let _ = fs::remove_file(&temp_exe);
            if !status.success() {
                process::exit(status.code().unwrap_or(1));
            }
        }
        other => {
            eprintln!("error: unknown command '{}'", other);
            print_usage();
            process::exit(1);
        }
    }
}

fn resolve_target<'a>(rest: &'a [String]) -> (PathBuf, Option<KryptManifest>, &'a [String]) {
    if let Some(first) = rest.first() {
        if !first.starts_with('-') {
            return (PathBuf::from(first), None, &rest[1..]);
        }
    }

    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Some((proj_root, manifest)) = project::find_manifest(&cwd) {
        let entry = proj_root.join(&manifest.entry);
        return (entry, Some(manifest), rest);
    }

    eprintln!("error: missing input file path and no 'krypt.toml' found in current directory");
    print_usage();
    process::exit(1);
}

fn parse_output_flag(rest: &[String]) -> Option<PathBuf> {
    let mut i = 0;
    while i < rest.len() {
        if rest[i] == "-o" && i + 1 < rest.len() {
            return Some(PathBuf::from(&rest[i + 1]));
        }
        i += 1;
    }
    None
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

fn build_native(c_code: &str, exe_path: &Path, manifest: Option<&KryptManifest>) {
    let temp_c = env::temp_dir().join(format!("krypt_tmp_{}.c", process::id()));
    if let Err(e) = fs::write(&temp_c, c_code) {
        eprintln!("error: failed to write temporary C file: {}", e);
        process::exit(1);
    }

    let mut cmd = Command::new("gcc");
    cmd.arg("-std=c99").arg("-O2").arg("-Wall");
    if let Some(m) = manifest {
        for flag in &m.cc_flags {
            cmd.arg(flag);
        }
    }
    cmd.arg(&temp_c).arg("-o").arg(exe_path);
    if let Some(m) = manifest {
        for lib in &m.libs {
            cmd.arg(format!("-l{}", lib));
        }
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
