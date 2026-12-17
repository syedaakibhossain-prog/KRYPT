//! Observable compatibility contracts across compiler, CLI, packages and editor.
use kryptc::{check_source, lsp::LspServer, project::parse_manifest};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

struct Workspace(PathBuf);
impl Workspace {
    fn new(label: &str) -> Self {
        let p = std::env::temp_dir().join(format!("krypt09_{}_{label}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn write(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    fn cli(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kryptc"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
    fn ok(&self, args: &[&str]) -> String {
        let out = self.cli(args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n")
    }
    fn rejects(&self, args: &[&str], reason: &str) {
        let out = self.cli(args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && err.contains(reason),
            "{args:?}: {err}"
        );
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn legacy_program_and_exit_code() {
    let w = Workspace::new("legacy");
    w.write("old.kr", include_str!("fixtures/compat_v08.kr"));
    assert_eq!(w.ok(&["run", "old.kr"]), "value=14, samples=3\n");
    w.write("exit.kr", "def main() -> i64:\n    return 7\n");
    assert_eq!(w.cli(&["run", "exit.kr"]).status.code(), Some(7));
    w.write(
        "old.kr",
        "def main():\n    let total = 3\n    println(\"{}\", totl)\n",
    );
    w.rejects(&["check", "old.kr"], "did you mean 'total'?");
    w.rejects(&["check", "old.kr"], "K0201");
}

#[test]
fn stable_diagnostics() {
    for (src, code) in [
        ("def main():\n    $\n", "K0100"),
        ("def main()\n    return\n", "K0101"),
        ("def main():\n    let x: i64 = true\n", "K0203"),
        (
            "def main():\n    let s = String.from(\"a\")\n    let t = s\n    println(\"{}\", s)\n",
            "K0301",
        ),
    ] {
        let d = check_source(src).unwrap_err();
        assert_eq!(d.code, code, "{d}");
        assert!(d.render("fixture.kr", src).contains(code));
    }
    let d = check_source("def hello():\n    return\ndef main():\n    helo()\n").unwrap_err();
    assert_eq!(d.code, "K0202");
    assert_eq!(d.hint.as_deref(), Some("did you mean 'hello'?"));
    let d = check_source("def main():\n    let cat = 1\n    let bat = 2\n    let z = rat\n")
        .unwrap_err();
    assert!(d.hint.is_none());
}

#[test]
fn dependency_graph_is_relocatable_and_locked() {
    let w = Workspace::new("graph");
    w.write(
        "krypt.toml",
        "[package]\nname='demo'\n[dependencies]\ncalc='lib/calc'\n",
    );
    w.write(
        "src/main.kr",
        "import calc\ndef main():\n    println(\"{}\", calc.answer())\n",
    );
    w.write(
        "lib/calc/krypt.toml",
        "[package]\nname='calc'\nentry='api.kr'\n[dependencies]\nbase='../base'\n",
    );
    w.write(
        "lib/calc/api.kr",
        "import base\ndef answer() -> i64:\n    return base.twice(21)\n",
    );
    w.write(
        "lib/base/krypt.toml",
        "[package]\nname='base'\nversion='1.0.0'\n",
    );
    w.write(
        "lib/base/src/main.kr",
        "def twice(n: i64) -> i64:\n    return n * 2\n",
    );
    w.rejects(&["check", "--locked"], "krypt.lock");
    w.rejects(&["check", "--locked"], "K0401");
    w.ok(&["lock"]);
    let lock = fs::read_to_string(w.0.join("krypt.lock")).unwrap();
    assert_eq!(w.ok(&["tree"]), lock);
    assert!(!lock.contains("krypt09_"));
    assert!(lock.contains("package base 1.0.0"));
    w.ok(&["lock"]);
    assert_eq!(lock, fs::read_to_string(w.0.join("krypt.lock")).unwrap());
    let crlf = lock.replace('\n', "\r\n");
    w.write("krypt.lock", &crlf);
    assert_eq!(w.ok(&["run", "--locked"]), "42\n");
    assert_eq!(crlf, fs::read_to_string(w.0.join("krypt.lock")).unwrap());
    w.write(
        "lib/base/krypt.toml",
        "[package]\nname='base'\nversion='1.0.1'\n",
    );
    for command in ["check", "emit-c", "build", "run", "test"] {
        w.rejects(&[command, "src/main.kr", "--locked"], "stale krypt.lock");
    }
    assert_eq!(crlf, fs::read_to_string(w.0.join("krypt.lock")).unwrap());
    w.write(
        "lib/base/krypt.toml",
        "[package]\nname='base'\n[dependencies]\ncalc='../calc'\n",
    );
    w.rejects(&["lock"], "dependency cycle");
    for command in ["tree", "lock", "check"] {
        w.rejects(&[command], "K0401");
    }
    w.write("lib/base/krypt.toml", "[package]\nname='other'\n");
    w.rejects(&["check"], "declares package");
}

#[test]
fn manifest_failures_and_safe_init() {
    let m = parse_manifest(
        "[package]\nname='demo'\n[build]\ncc_flags=['-DVALUE=#1', '-Wl,a,b',] # tail\n",
    )
    .unwrap();
    assert_eq!(m.cc_flags, ["-DVALUE=#1", "-Wl,a,b"]);
    for bad in [
        "name='bad/path'",
        "name='oops",
        "entry='../main.kr'",
        "version='1'",
        "typ='foo'",
        "name='ok'\nname='dup'",
    ] {
        let e = parse_manifest(&format!("[package]\n{bad}")).unwrap_err();
        assert!(e.contains("line "), "{e}");
    }
    let w = Workspace::new("init");
    w.write("src/main.kr", "keep");
    w.rejects(&["init"], "existing src/main.kr");
    assert_eq!(fs::read_to_string(w.0.join("src/main.kr")).unwrap(), "keep");
    w.write("krypt.toml", "[package]\nname='unterminated");
    w.rejects(&["check"], "line 2");
    w.rejects(&["check", "src/main.kr"], "line 2");
}

fn reply(server: &mut LspServer, msg: &str) -> String {
    let (out, _) = server.handle_message(msg);
    assert_eq!(out.len(), 1, "{msg}");
    out[0].clone()
}

#[test]
fn editor_navigation_utf16_and_lifecycle() {
    let mut s = LspServer::new();
    let init = reply(&mut s, r#"{"id":1,"method":"initialize"}"#);
    for cap in [
        "definitionProvider",
        "completionProvider",
        "documentSymbolProvider",
        "hoverProvider",
    ] {
        assert!(init.contains(cap), "{init}");
    }
    let open = reply(
        &mut s,
        r#"{"method":"textDocument/didOpen","params":{"textDocument":{"uri":"untitled:demo","text":"def inc(n: i64) -> i64:\n    return n + 1\ndef main():\n    println(\"\ud83d\ude00 {}\", inc(1))\n"}}}"#,
    );
    assert!(open.contains(r#""diagnostics":[]"#), "{open}");
    let sym = reply(
        &mut s,
        r#"{"id":2,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"untitled:demo"}}}"#,
    );
    assert!(
        sym.contains(r#""name":"inc""#) && sym.contains(r#""name":"main""#),
        "{sym}"
    );
    let def = reply(
        &mut s,
        r#"{"id":3,"method":"textDocument/definition","params":{"textDocument":{"uri":"untitled:demo"},"position":{"line":3,"character":22}}}"#,
    );
    assert!(def.contains(r#""start":{"line":0,"character":4}"#), "{def}");
    let items = reply(
        &mut s,
        r#"{"id":4,"method":"textDocument/completion","params":{"textDocument":{"uri":"untitled:demo"},"position":{"line":3,"character":22}}}"#,
    );
    assert!(items.contains(r#""label":"inc""#) && items.contains(r#""label":"match""#));
    let changed = reply(
        &mut s,
        r#"{"method":"textDocument/didChange","params":{"textDocument":{"uri":"untitled:demo"},"contentChanges":[{"text":"def main():\n    println(\"\ud83d\ude00 {}\", missing)\n"}]}}"#,
    );
    assert!(
        changed.contains("K0201") && changed.contains(r#""start":{"line":1,"character":21}"#),
        "{changed}"
    );
    let closed = reply(
        &mut s,
        r#"{"method":"textDocument/didClose","params":{"textDocument":{"uri":"untitled:demo"}}}"#,
    );
    assert!(closed.contains(r#""diagnostics":[]"#));
    assert!(reply(&mut s, "{").contains("-32700"));
    reply(&mut s, r#"{"id":5,"method":"shutdown"}"#);
    assert!(reply(&mut s, r#"{"id":6,"method":"initialize"}"#).contains("-32600"));
    assert!(s.handle_message(r#"{"method":"exit"}"#).1);
}

#[test]
fn reads_legacy_tensor_bytes_and_rejects_truncation() {
    let w = Workspace::new("tensor");
    for (header, payload) in [
        ("KTENSOR1", 1.25_f64.to_ne_bytes().to_vec()),
        ("KTENSOR2", 1.25_f32.to_ne_bytes().to_vec()),
    ] {
        let mut file = header.as_bytes().to_vec();
        file.extend(1_i64.to_ne_bytes());
        file.extend(1_i64.to_ne_bytes());
        file.extend(payload);
        fs::write(w.0.join(header), file).unwrap();
    }
    w.write("broken", "KTENSOR2");
    w.write(
        "main.kr",
        r#"def main() -> Result[(), str]:
    let a = Tensor.load("KTENSOR1")?
    let b = Tensor.load("KTENSOR2")?
    let truncated = Tensor.load("broken")
    assert(truncated.is_err(), "short record")
    assert(not a.is_f32() and b.is_f32(), "dtype")
    assert(a.at(0, 0) == 1.25 and b.at(0, 0) == 1.25, "payload")
    return Ok(())
"#,
    );
    w.ok(&["run", "main.kr"]);
}

#[test]
fn dependency_cannot_inherit_an_unrelated_app_module() {
    let w = Workspace::new("isolation");
    w.write(
        "krypt.toml",
        "[package]\nname='app'\n[dependencies]\nlib='lib'\n",
    );
    w.write(
        "src/main.kr",
        "import lib\ndef main():\n    println(\"{}\", lib.x())\n",
    );
    w.write("src/private.kr", "def number() -> i64:\n    return 9\n");
    w.write("lib/krypt.toml", "[package]\nname='lib'\n");
    w.write(
        "lib/src/main.kr",
        "import private\ndef x() -> i64:\n    return private.number()\n",
    );
    w.rejects(&["check"], "K0402");
    w.write("lib/src/private.kr", "def number() -> i64:\n    return 3\n");
    w.ok(&["check"]);
}

#[test]
fn compiler_outputs_cannot_replace_sources() {
    let w = Workspace::new("outputs");
    let app = "import helper\ndef main():\n    println(\"{}\", helper.value())\n";
    let helper = "def value() -> i64:\n    return 42\n";
    w.write("src/main.kr", app);
    w.write("src/helper.kr", helper);
    for cmd in ["emit-c", "build"] {
        for target in ["./src/main.kr", "src/../src/helper.kr"] {
            w.rejects(&[cmd, "src/main.kr", "-o", target], "overwrite source");
        }
    }
    assert_eq!(fs::read_to_string(w.0.join("src/main.kr")).unwrap(), app);
    assert_eq!(
        fs::read_to_string(w.0.join("src/helper.kr")).unwrap(),
        helper
    );
    w.write("output.c", "old build");
    w.ok(&["emit-c", "src/main.kr", "-o", "output.c"]);
    assert!(fs::read_to_string(w.0.join("output.c"))
        .unwrap()
        .contains("main("));
}

#[test]
fn unicode_lex_errors_preserve_the_complete_scalar() {
    for (line, bad, col) in [
        ("    😀", "😀", 5),
        (r#"    println("é\λ")"#, "\\λ", 15),
        ("    println(\"oops\\", "\\\n", 18),
    ] {
        let src = format!("def main():\n{line}\n");
        let d = check_source(&src).unwrap_err();
        assert_eq!(d.code, "K0100");
        assert_eq!(&src[d.span.start..d.span.end], bad);
        assert!(d.render("u.kr", &src).contains(&format!("u.kr:2:{col}")));
        assert!(d.message.contains(bad));
    }
}

#[test]
fn formatting_preserves_nested_control_flow_and_continuations() {
    let src = "def main():\n    if false:\n        println(\"skip\")\n  # unusual indentation\n        println(\"still skipped\")\n    println(\n\"always\"\n    )\n";
    let formatted = kryptc::fmt::format_source(src).unwrap();
    assert_eq!(formatted, kryptc::fmt::format_source(&formatted).unwrap());
    let w = Workspace::new("format");
    w.write("main.kr", &formatted);
    assert_eq!(w.ok(&["run", "main.kr"]), "always\n");
}

#[test]
fn v09_dense_model_wire_format() {
    let w = Workspace::new("dense");
    // Independently encode one linear layer: y = 2x + 1, with Float32 parameters.
    let mut bytes = b"KDENSE01\x01".to_vec();
    for value in [2.0_f32, 1.0] {
        bytes.extend(b"KTENSOR2");
        bytes.extend(1_i64.to_ne_bytes());
        bytes.extend(1_i64.to_ne_bytes());
        bytes.extend(value.to_ne_bytes());
    }
    bytes.push(0);
    fs::write(w.0.join("old.kmodel"), &bytes).unwrap();
    fs::write(w.0.join("short.kmodel"), &bytes[..bytes.len() - 1]).unwrap();
    w.write(
        "main.kr",
        r#"def main() -> Result[(), str]:
    let old = DenseModel.load("old.kmodel")?
    let input = Tensor.ones_f32(1, 1)
    let y = old.predict(&input)?
    assert(y.is_f32() and y.at(0, 0) == 3.0, "v0.9 inference")
    old.save("new.kmodel")?
    let short = DenseModel.load("short.kmodel")
    assert(short.is_err(), "missing terminator")
    return Ok(())
"#,
    );
    w.ok(&["run", "main.kr"]);
    assert_eq!(fs::read(w.0.join("new.kmodel")).unwrap(), bytes);
}
