use crate::span::Span;

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Keywords
    Def,
    Fn,
    Let,
    Mut,
    Struct,
    Enum,
    Trait,
    Dyn,
    Impl,
    SelfVal,
    Match,
    Case,
    If,
    Elif,
    Else,
    While,
    For,
    In,
    Break,
    Continue,
    Return,
    And,
    Or,
    Not,
    True,
    False,
    As,
    Unsafe,
    Extern,
    Import,
    Parallel,
    Spawn,

    // Identifiers & Literals
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),

    // Delimiters & Punctuation
    Colon,
    Comma,
    Dot,
    DotDot,
    DotDotEq,
    Arrow,    // ->
    FatArrow, // =>
    Question, // ?
    At,       // @
    LParen,
    RParen,
    LBracket,
    RBracket,

    // Operators
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    EqEq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Amp,
    Pipe,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,

    // Structure
    Newline,
    Indent,
    Dedent,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}
