pub mod ast;
pub mod checker;
pub mod codegen;
pub mod lexer;
pub mod parser;
pub mod span;
pub mod token;
pub mod types;

use crate::span::Diagnostic;

pub fn compile_to_c(source: &str) -> Result<String, Diagnostic> {
    let tokens = lexer::lex(source)?;
    let module = parser::parse(&tokens)?;
    let checked = checker::check(&module)?;
    Ok(codegen::emit_c(&module, &checked))
}

pub fn check_source(source: &str) -> Result<checker::CheckedModule, Diagnostic> {
    let tokens = lexer::lex(source)?;
    let module = parser::parse(&tokens)?;
    checker::check(&module)
}
