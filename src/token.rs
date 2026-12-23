use std::fmt;

/// The kind of a token, without any source-location information.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Eof,

    Ident(String),
    Int(String),
    String(String),

    Assign,
    Plus,
    Minus,
    Asterisk,
    Slash,
    Percent,
    Bang,
    Equal,
    NotEqual,
    Lt,
    Gt,
    Lte,
    Gte,
    Ampersand,

    Comma,
    Colon,
    Semicolon,
    Arrow,

    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,

    Let,
    Fn,
    If,
    Else,
    While,
    Return,
}

impl TokenKind {
    /// Turns an identifier into its keyword token, or keeps it as `Ident`.
    pub fn from_symbol(symbol: &str) -> Self {
        use TokenKind::*;

        match symbol {
            "let" => Let,
            "fn" => Fn,
            "if" => If,
            "else" => Else,
            "while" => While,
            "return" => Return,
            _ => Ident(symbol.to_string()),
        }
    }
}

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use TokenKind::*;

        match self {
            Eof => write!(f, "<eof>"),

            Ident(name) => write!(f, "{name}"),
            Int(lit) => write!(f, "{lit}"),
            String(lit) => write!(f, "\"{lit}\""),

            Assign => write!(f, "="),
            Plus => write!(f, "+"),
            Minus => write!(f, "-"),
            Asterisk => write!(f, "*"),
            Slash => write!(f, "/"),
            Percent => write!(f, "%"),
            Bang => write!(f, "!"),
            Equal => write!(f, "=="),
            NotEqual => write!(f, "!="),
            Lt => write!(f, "<"),
            Gt => write!(f, ">"),
            Lte => write!(f, "<="),
            Gte => write!(f, ">="),
            Ampersand => write!(f, "&"),

            Comma => write!(f, ","),
            Colon => write!(f, ":"),
            Semicolon => write!(f, ";"),
            Arrow => write!(f, "->"),

            LParen => write!(f, "("),
            RParen => write!(f, ")"),
            LBracket => write!(f, "["),
            RBracket => write!(f, "]"),
            LBrace => write!(f, "{{"),
            RBrace => write!(f, "}}"),

            Let => write!(f, "let"),
            Fn => write!(f, "fn"),
            If => write!(f, "if"),
            Else => write!(f, "else"),
            While => write!(f, "while"),
            Return => write!(f, "return"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Position {
    pub offset: usize,
    pub line: u32,
    pub column: u32,
}

/// A token together with the part of the source it was read from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Token {
    pub kind: TokenKind,
    pub position: Position,
}
