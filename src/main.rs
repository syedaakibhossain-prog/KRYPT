use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

fn print_usage() {
    eprintln!("Krypt Compiler (kryptc v0.1.0)");
    eprintln!();
    eprintln!("Usage:");
    eprintln!("  kryptc check <file.kr>              Type-check and borrow-check a Krypt source file");
    eprintln!("  kryptc emit-c <file.kr> [-o out.c]  Compile Krypt source to C99");
    eprintln!("  kryptc build <file.kr> [-o out]     Compile Krypt source to a native binary via gcc");
    eprintln!("  kryptc run <file.kr>                Compile and immediately execute a Krypt program");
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

    if args.len() < 2 {
        eprintln!("error: missing input file path");
        print_usage();
        process::exit(1);
    }

    let input_path = PathBuf::from(&args[1]);
    let out_flag = parse_output_flag(&args[2..]);

    let source = match fs::read_to_string(&input_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: failed to read '{}': {}", input_path.display(), e);
            process::exit(1);
        }
    };

    let filename = input_path.to_string_lossy();

    match cmd {
        "check" => {
            if let Err(diag) = kryptc::check_source(&source) {
                eprint!("{}", diag.render(&filename, &source));
                process::exit(1);
            }
            println!("OK: {} passed type and borrow checks", filename);
        }
        "emit-c" => {
            let c_code = compile_or_exit(&filename, &source);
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
            let c_code = compile_or_exit(&filename, &source);
            let exe_path = out_flag.unwrap_or_else(|| default_exe_path(&input_path));
            build_native(&c_code, &exe_path);
            println!("Built {}", exe_path.display());
        }
        "run" => {
            let c_code = compile_or_exit(&filename, &source);
            let temp_exe = env::temp_dir().join(format!(
                "krypt_run_{}{}",
                process::id(),
                exe_suffix()
            ));
            build_native(&c_code, &temp_exe);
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

fn compile_or_exit(filename: &str, source: &str) -> String {
    match kryptc::compile_to_c(source) {
        Ok(c) => c,
        Err(diag) => {
            eprint!("{}", diag.render(filename, source));
            process::exit(1);
        }
    }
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

fn build_native(c_code: &str, exe_path: &Path) {
    let temp_c = env::temp_dir().join(format!("krypt_tmp_{}.c", process::id()));
    if let Err(e) = fs::write(&temp_c, c_code) {
        eprintln!("error: failed to write temporary C file: {}", e);
        process::exit(1);
    }

    let output = Command::new("gcc")
        .arg("-std=c99")
        .arg("-O2")
        .arg("-Wall")
        .arg(&temp_c)
        .arg("-o")
        .arg(exe_path)
        .output();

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
