pub mod ast;
pub mod checker;
pub mod codegen;
pub mod fmt;
pub mod lexer;
pub mod loader;
pub mod lsp;
pub mod parser;
pub mod project;
pub mod span;
pub mod token;
pub mod types;

use std::path::Path;

use crate::span::Diagnostic;

pub fn compile_to_c(source: &str) -> Result<String, Diagnostic> {
    let tokens = lexer::lex(source)?;
    let module = parser::parse(&tokens)?;
    let checked = checker::check(&module)?;
    Ok(codegen::emit_c(&module, &checked))
}

pub fn compile_to_c_tests(source: &str) -> Result<String, Diagnostic> {
    let tokens = lexer::lex(source)?;
    let module = parser::parse(&tokens)?;
    let checked = checker::check(&module)?;
    Ok(codegen::emit_c_tests(&module, &checked))
}

pub fn check_source(source: &str) -> Result<checker::CheckedModule, Diagnostic> {
    let tokens = lexer::lex(source)?;
    let module = parser::parse(&tokens)?;
    checker::check(&module)
}

pub fn check_file(path: &Path) -> Result<loader::LoadedProgram, String> {
    let loaded = loader::load_program(path).map_err(|e| e.render())?;
    checker::check_with_modules(&loaded.module, &loaded.module_aliases)
        .map_err(|d| d.render(&loaded.entry_filename, &loaded.entry_source))?;
    Ok(loaded)
}

pub fn compile_file_to_c(path: &Path) -> Result<(loader::LoadedProgram, String), String> {
    compile_file_with(path, codegen::emit_c)
}

pub fn compile_file_to_c_tests(path: &Path) -> Result<(loader::LoadedProgram, String), String> {
    compile_file_with(path, codegen::emit_c_tests)
}

fn compile_file_with(
    path: &Path,
    emit: fn(&ast::Module, &checker::CheckedModule) -> String,
) -> Result<(loader::LoadedProgram, String), String> {
    let loaded = loader::load_program(path).map_err(|e| e.render())?;
    let checked = checker::check_with_modules(&loaded.module, &loaded.module_aliases)
        .map_err(|d| d.render(&loaded.entry_filename, &loaded.entry_source))?;
    let c = emit(&loaded.module, &checked);
    Ok((loaded, c))
}
