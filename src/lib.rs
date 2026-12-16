pub mod ast;
pub mod cfg;
pub mod checker;
pub mod codegen;
pub mod drops;
pub mod fmt;
pub mod hir;
pub mod lexer;
pub mod loader;
pub mod lsp;
pub mod parser;
pub mod project;
pub mod source;
pub mod span;
pub mod stdlib;
pub mod token;
pub mod types;

use std::path::Path;

use crate::span::Diagnostic;

pub fn compile_to_c(source: &str) -> Result<String, Diagnostic> {
    let (module, checked) = check_buffer(source)?;
    Ok(codegen::emit_c(&module, &checked))
}

pub fn compile_to_c_tests(source: &str) -> Result<String, Diagnostic> {
    let (module, checked) = check_buffer(source)?;
    Ok(codegen::emit_c_tests(&module, &checked))
}

pub fn check_source(source: &str) -> Result<checker::CheckedModule, Diagnostic> {
    check_buffer(source).map(|(_, checked)| checked)
}

fn check_buffer(source: &str) -> Result<(ast::Module, checker::CheckedModule), Diagnostic> {
    let (module, sources) = loader::parse_source(source)?;
    let checked = checker::check(&module).map_err(|d| sources.for_entry(d))?;
    Ok((module, checked))
}

pub struct CompileOutput {
    pub loaded: loader::LoadedProgram,
    pub c_code: String,
    pub needs_math: bool,
    pub needs_threads: bool,
}

pub fn check_file(path: &Path) -> Result<loader::LoadedProgram, String> {
    let loaded = loader::load_program(path).map_err(|e| e.render())?;
    checker::check_with_modules(&loaded.module, &loaded.module_aliases)
        .map_err(|d| loaded.sources.render(&d))?;
    Ok(loaded)
}

pub fn check_file_with_override(
    path: &Path,
    override_source: &str,
) -> Result<checker::CheckedModule, Diagnostic> {
    let loaded = loader::load_program_with_override(path, override_source)
        .map_err(loader::LoadError::for_entry)?;
    checker::check_with_modules(&loaded.module, &loaded.module_aliases)
        .map_err(|d| loaded.sources.for_entry(d))
}

pub fn compile_file_to_c(path: &Path) -> Result<(loader::LoadedProgram, String), String> {
    let out = compile_file_with_meta(path, codegen::emit_c)?;
    Ok((out.loaded, out.c_code))
}

pub fn compile_file_to_c_tests(path: &Path) -> Result<(loader::LoadedProgram, String), String> {
    let out = compile_file_with_meta(path, codegen::emit_c_tests)?;
    Ok((out.loaded, out.c_code))
}

pub fn compile_file_to_c_full(path: &Path) -> Result<CompileOutput, String> {
    compile_file_with_meta(path, codegen::emit_c)
}

pub fn compile_file_to_c_tests_full(path: &Path) -> Result<CompileOutput, String> {
    compile_file_with_meta(path, codegen::emit_c_tests)
}

fn compile_file_with_meta(
    path: &Path,
    emit: fn(&ast::Module, &checker::CheckedModule) -> String,
) -> Result<CompileOutput, String> {
    let loaded = loader::load_program(path).map_err(|e| e.render())?;
    let checked = checker::check_with_modules(&loaded.module, &loaded.module_aliases)
        .map_err(|d| loaded.sources.render(&d))?;
    let needs_math = checked.needs_math;
    let needs_threads = checked.needs_threads;
    let c_code = emit(&loaded.module, &checked);
    Ok(CompileOutput {
        loaded,
        c_code,
        needs_math,
        needs_threads,
    })
}
