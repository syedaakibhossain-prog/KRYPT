use kryptc::cfg::{ControlFlowGraph, Terminator};
use kryptc::hir::StmtKind;
use kryptc::source::FileId;
use kryptc::types::Type;
use kryptc::{check_file, check_file_with_override, check_source, compile_file_to_c};
use std::{fs, path::PathBuf};

struct Project(PathBuf);

impl Project {
    fn new(label: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("krypt_foundations_{}_{label}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn nested_dependency_diagnostics_use_the_original_source() {
    let project = Project::new("diagnostics");
    let entry = project.write("main.kr", "import middle\ndef main():\n    return\n");
    project.write("middle.kr", "import leaf\ndef helper():\n    return\n");
    project.write("leaf.kr", "def broken():\n    let leaf_value: i64 = true\n");
    for err in [
        check_file(&entry).unwrap_err(),
        compile_file_to_c(&entry).unwrap_err(),
    ] {
        assert!(err.contains("leaf.kr:2:"), "{err}");
        assert!(err.contains("let leaf_value: i64 = true"), "{err}");
        assert!(!err.contains("def main()"), "{err}");
    }
    let buffer = "# unsaved\nimport middle\ndef main():\n    return\n";
    for src in [
        "def broken():\n    let leaf_value: i64 = true\n",
        "def broken(:\n",
        "def broken():\n    let x = $\n",
    ] {
        project.write("leaf.kr", src);
        let err = check_file_with_override(&entry, buffer).unwrap_err();
        assert!(err.message.contains("leaf.kr:"), "{err}");
        assert_eq!(err.span.id.file, FileId::ENTRY);
        assert_eq!(err.span.line, 2);
    }
}

#[test]
fn shared_imports_have_one_source_snapshot_and_distinct_node_ids() {
    let project = Project::new("files");
    let entry = project.write(
        "main.kr",
        "import one\nimport two\ndef main():\n    return\n",
    );
    project.write("shared.kr", "def common():\n    return\n");
    for name in ["one.kr", "two.kr"] {
        project.write(name, "import shared\ndef f():\n    let x = 1\n");
    }
    let loaded = check_file(&entry).unwrap();
    assert_eq!(loaded.sources.files().count(), 4);
    let checked =
        kryptc::checker::check_with_modules(&loaded.module, &loaded.module_aliases).unwrap();
    let nodes: Vec<_> = checked
        .mono_fns
        .iter()
        .flat_map(|f| f.info.let_types.values())
        .collect();
    assert_eq!(nodes.len(), 2);
    assert_eq!(nodes[0].span.start, nodes[1].span.start);
    assert_ne!(nodes[0].span.id.file, nodes[1].span.id.file);
    assert_ne!(nodes[0].span.id, nodes[1].span.id);
    let override_src = "def main():\n    let local = true\n";
    let changed = kryptc::loader::load_program_with_override(&entry, override_src).unwrap();
    assert_eq!(&*changed.sources.file(FileId::ENTRY).text, override_src);
    assert_eq!(changed.sources.files().count(), 1);
}

#[test]
fn hover_ignores_a_shorter_expression_in_an_import_at_the_same_offset() {
    let project = Project::new("hover_\u{e9}");
    let src = "import dep\ndef main():\n    let x = true\n";
    let path = project.write("main.kr", src);
    // Equal byte offsets for the initializers. A cross-file search would prefer 1.
    let dep = "# padding!\ndef work():\n    let x = 1\n";
    assert_eq!(src.find("true"), dep.find('1'));
    project.write("dep.kr", dep);
    let path = path
        .to_string_lossy()
        .replace('\\', "/")
        .replace(' ', "%20")
        .replace('\u{e9}', "%C3%A9");
    let uri = if cfg!(windows) {
        format!("file:///{path}")
    } else {
        format!("file://{path}")
    };
    let mut server = kryptc::lsp::LspServer::new();
    let open = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"URI","text":"SOURCE"}}}"#
        .replace("URI",&uri).replace("SOURCE",&src.replace('\n',"\\n"));
    let (out, _) = server.handle_message(&open);
    assert!(out[0].contains("\"diagnostics\":[]"), "{out:?}");
    let hover = r#"{"jsonrpc":"2.0","id":1,"method":"textDocument/hover","params":{"textDocument":{"uri":"URI"},"position":{"line":2,"character":12}}}"#.replace("URI",&uri);
    let (out, _) = server.handle_message(&hover);
    assert!(out[0].contains("bool"), "{out:?}");
}

#[test]
fn ids_survive_whitespace_and_distinguish_equal_ranges() {
    let a = check_source("def main():\n    println(1)\n").unwrap();
    let b = check_source("# shifted\n\ndef main():\n    println(1)\n").unwrap();
    let one = &a.mono_fns[0].body[0];
    let two = &b.mono_fns[0].body[0];
    assert_eq!(one.span.id, two.span.id);
    assert_ne!(one.span.start, two.span.start);
    let StmtKind::Expr(call) = &one.kind else {
        panic!()
    };
    assert_eq!(call.span.start, one.span.start);
    assert_eq!(call.span.end, one.span.end);
    assert_ne!(call.span.id, one.span.id);
    assert!(a.mono_fns[0].info.call_targets.contains_key(&call.span.id));
}

#[test]
fn generic_instances_keep_separate_typed_bodies() {
    let checked = check_source(
        r#"
def identity[T](v: T) -> T:
    let result = v
    return result

def main():
    let a = identity(10)
    let b = identity(true)
"#,
    )
    .unwrap();
    let mut types = Vec::new();
    let mut ids = Vec::new();
    for f in checked.mono_fns.iter().filter(|f| f.c_name != "main") {
        let StmtKind::Let { ty, .. } = &f.body[0].kind else {
            panic!()
        };
        types.push(ty.clone());
        ids.push(f.body[0].span.id);
        assert!(!f.cfg.can_fall_through());
    }
    assert_eq!(types.len(), 2);
    assert!(types.contains(&Type::I64) && types.contains(&Type::Bool));
    assert_eq!(ids[0], ids[1]);
}

#[test]
fn cfg_routes_nested_break_and_continue_to_their_own_loops() {
    let checked = check_source(
        r#"
def main():
    for i in 0..3:
        while true:
            if i == 0:
                continue
            break
        continue
"#,
    )
    .unwrap();
    let graph = &checked.mono_fns[0].cfg;
    let block = |id| &graph.block(id).terminator;
    let Terminator::Goto(outer) = *block(ControlFlowGraph::ENTRY) else {
        panic!()
    };
    let Terminator::Iterate { body, done, .. } = *block(outer) else {
        panic!()
    };
    let Terminator::Goto(inner) = *block(body) else {
        panic!()
    };
    let Terminator::Branch { yes, no: exit, .. } = *block(inner) else {
        panic!()
    };
    let Terminator::Branch { yes: cont, no, .. } = *block(yes) else {
        panic!()
    };
    let Terminator::Goto(brk) = *block(no) else {
        panic!()
    };
    assert!(matches!(block(cont),Terminator::Goto(id) if *id == inner));
    assert!(matches!(block(brk),Terminator::Goto(id) if *id == exit));
    assert!(matches!(block(exit),Terminator::Goto(id) if *id == outer));
    assert!(matches!(block(done), Terminator::Fallthrough));
    assert!(graph.can_fall_through());
}

#[test]
fn return_coverage_respects_exhaustive_matches_and_zero_iterations() {
    let checked = check_source(
        r#"
def choose(b: bool) -> i64:
    match b:
        case true:
            return 1
        case false:
            return 2

def main():
    return
"#,
    )
    .unwrap();
    let choose = checked
        .mono_fns
        .iter()
        .find(|f| f.c_name == "choose")
        .unwrap();
    assert!(!choose.cfg.can_fall_through());
    assert!(matches!(
        choose.body[0].kind,
        StmtKind::Match {
            exhaustive: true,
            ..
        }
    ));
    for body in [
        "    while b:\n        return 1",
        "    match b:\n        case true:\n            return 1",
        "    if b:\n        return 1",
    ] {
        let err = check_source(&format!(
            "def choose(b: bool) -> i64:\n{body}\n\ndef main():\n    return\n"
        ))
        .unwrap_err();
        assert!(err.message.contains("all control-flow paths"), "{err}");
    }
}

#[test]
fn invalid_entry_signature_reports_the_function_line() {
    let err = check_source("# header\n\ndef main(x: i64):\n    return\n").unwrap_err();
    assert_eq!(err.span.line, 3);
    assert!(err.message.contains("cannot take parameters"));
}

#[test]
fn typed_hir_records_the_element_type_and_keeps_the_c_backend_in_sync() {
    let src = "def main():\n    let values = [true, false]\n    for flag in values:\n        println(\"{}\", flag)\n";
    let checked = check_source(src).unwrap();
    let body = &checked.mono_fns[0].body;
    assert!(matches!(
        &body[1].kind,
        StmtKind::For {
            element: Type::Bool,
            ..
        }
    ));
    assert!(kryptc::compile_to_c(src).unwrap().contains("bool flag ="));
}

#[test]
fn bundled_packages_are_loaded_once_and_imported_per_file() {
    let project = Project::new("std_packages");
    project.write(
        "other.kr",
        "import std.math\ndef magnitude(n: f64) -> f64:\n    return math.abs(n)\n",
    );
    let src = "import other\nimport std.math\ndef main():\n    println(\"{}\", std.math.abs(other.magnitude(-4.0)))\n";
    let path = project.write("main.kr", src);
    let (loaded, c) = compile_file_to_c(&path).unwrap();
    assert_eq!(
        loaded
            .sources
            .files()
            .filter(|(_, file)| file.filename == "stdlib/math.kr")
            .count(),
        1
    );
    assert!(c.contains("krypt_std_math_abs"));
    assert!(!c.contains("krypt_std_stats_sum"));
    let err = check_file_with_override(&path, &src.replace("import std.math\n", "")).unwrap_err();
    assert!(err.message.contains("not imported"), "{err:?}");
    assert_eq!(err.span.line, 3);
}
