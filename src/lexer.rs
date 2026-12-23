use std::fmt::Display;

use anyhow::{Result, anyhow, bail};

use crate::token::{Position, Token, TokenKind};

pub struct Lexer {
    input: Vec<u8>,
    position: Position,
}

impl Lexer {
    pub fn new(input: Vec<u8>) -> Self {
        Self {
            input,
            position: Position {
                offset: 0,
                line: 1,
                column: 1,
            },
        }
    }

    /// Reads the next token together with its source span.
    pub fn next_token(&mut self) -> Result<Token> {
        self.skip_trivia();
        let start = self.position;
        let kind = self.scan_token(start)?;
        let span = Span::new(start, self.position);
        Ok(Token { kind, span })
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.position.offset).copied()
    }

    /// Consumes and returns the current byte, updating line/column tracking.
    fn advance(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.position.offset += 1;

        if byte == b'\n' {
            self.position.line += 1;
            self.position.column = 1;
        } else {
            self.position.column += 1;
        }

        Some(byte)
    }

    /// Skips spaces, newlines, and `//` comments. Uses a loop so long runs of
    /// comments cannot overflow the stack.
    fn skip_trivia(&mut self) {
        loop {
            while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                self.advance();
            }

            if self.peek() == Some(b'/') && self.peek_next() == Some(b'/') {
                while let Some(byte) = self.peek() {
                    if byte == b'\n' {
                        break;
                    }
                    self.advance();
                }
                continue;
            }

            break;
        }
    }

    fn scan_token(&mut self, start: Position) -> Result<TokenKind> {
        use TokenKind::*;

        let Some(byte) = self.advance() else {
            return Ok(Eof);
        };

        Ok(match byte {
            b'=' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    Equal
                } else {
                    Assign
                }
            }
            b'<' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    Lte
                } else {
                    Lt
                }
            }
            b'>' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    Gte
                } else {
                    Gt
                }
            }
            b'+' => Plus,
            b'-' => {
                if self.peek() == Some(b'>') {
                    self.advance();
                    Arrow
                } else {
                    Minus
                }
            }
            b'*' => Asterisk,
            b'/' => Slash,
            b'%' => Percent,
            b'!' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    NotEqual
                } else {
                    Bang
                }
            }
            b'&' => Ampersand,
            b',' => Comma,
            b':' => Colon,
            b';' => Semicolon,
            b'(' => LParen,
            b')' => RParen,
            b'[' => LBracket,
            b']' => RBracket,
            b'{' => LBrace,
            b'}' => RBrace,
            b'"' => self.scan_string(self.position)?,
            b'0'..=b'9' => self.scan_int()?,
            byte if is_ident_start(byte) => self.scan_ident()?,
            ch => bail!("illegal byte {}", ch),
        })
    }

    /// Consumes a one-character symbol and returns its token kind.
    fn finish_single(&mut self, expected: u8, kind: TokenKind) -> TokenKind {
        debug_assert_eq!(self.peek(), Some(expected));
        self.advance();
        kind
    }

    /// Consumes a symbol that may have a second character, e.g. `=` or `==`.
    fn finish_two_byte_symbol(&mut self, second: u8, two: TokenKind, one: TokenKind) -> TokenKind {
        self.advance();
        if self.peek() == Some(second) {
            self.advance();
            two
        } else {
            one
        }
    }

    fn scan_ident(&mut self) -> Result<TokenKind> {
        let start = self.pos;

        while matches!(self.peek(), Some(byte) if is_ident_continue(byte)) {
            self.advance();
        }

        let text = std::str::from_utf8(&self.input[start..self.pos])
            .expect("identifiers are ASCII by construction");

        Ok(TokenKind::from_symbol(text))
    }

    fn scan_int(&mut self) -> Result<TokenKind> {
        let start = self.pos;

        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.advance();
        }

        // `123abc` is almost certainly a typo, not two tokens in a row.
        if matches!(self.peek(), Some(byte) if is_ident_start(byte)) {
            let at = self.position();
            let suffix = self.peek().unwrap();
            return Err(self.error_at(
                at,
                format!(
                    "invalid integer literal: unexpected {} after digits",
                    describe_byte(suffix)
                ),
            ));
        }

        let text = std::str::from_utf8(&self.input[start..self.pos])
            .expect("digits are ASCII by construction");

        Ok(TokenKind::Int(text.to_string()))
    }

    /// Scans a string literal starting at the opening quote.
    ///
    /// Escapes are decoded into their real bytes here, so later stages see the
    /// string's actual contents and length. Supported: `\n`, `\r`, `\t`, `\\`,
    /// `\"`, `\0`, and `\xNN`.
    fn scan_string(&mut self, opening: Position) -> Result<TokenKind> {
        self.advance(); // opening quote

        let mut bytes = Vec::new();

        loop {
            let Some(byte) = self.peek() else {
                return Err(self.error_at(opening, "unterminated string literal"));
            };

            match byte {
                b'"' => {
                    self.advance();
                    break;
                }
                b'\n' | b'\r' => {
                    return Err(self.error_at(
                        self.position(),
                        "newline in string literal (missing closing quote?)",
                    ));
                }
                b'\\' => {
                    self.advance();
                    bytes.push(self.scan_escape(opening)?);
                }
                _ => {
                    bytes.push(byte);
                    self.advance();
                }
            }
        }

        // `TokenKind::String` currently stores a `String`. Decoded `\xNN` bytes
        // must therefore form valid UTF-8; rejecting invalid sequences here is
        // better than producing a broken String.
        let text = String::from_utf8(bytes).map_err(|_| {
            self.error_at(
                opening,
                "string literal is not valid UTF-8 after decoding escapes",
            )
        })?;

        Ok(TokenKind::String(text))
    }

    /// Scans one escape sequence. The backslash has already been consumed.
    fn scan_escape(&mut self, opening: Position) -> Result<u8> {
        let escape_at = self.position();

        let Some(code) = self.advance() else {
            return Err(self.error_at(opening, "unterminated string literal"));
        };

        match code {
            b'n' => Ok(b'\n'),
            b'r' => Ok(b'\r'),
            b't' => Ok(b'\t'),
            b'\\' => Ok(b'\\'),
            b'"' => Ok(b'"'),
            b'0' => Ok(0),
            b'x' => self.scan_hex_byte(escape_at),
            other => Err(self.error_at(
                escape_at,
                format!("unknown escape sequence \\{}", describe_byte(other)),
            )),
        }
    }

    /// Scans the two hex digits of a `\xNN` escape. The `x` is already consumed.
    fn scan_hex_byte(&mut self, escape_at: Position) -> Result<u8> {
        let high = self.peek().and_then(hex_value);
        let low = self.peek_next().and_then(hex_value);

        match (high, low) {
            (Some(high), Some(low)) => {
                self.advance();
                self.advance();
                Ok(high * 16 + low)
            }
            _ => Err(self.error_at(escape_at, "expected two hex digits after \\x")),
        }
    }
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_continue(byte: u8) -> bool {
    is_ident_start(byte) || byte.is_ascii_digit()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Formats a byte for error messages: printable ASCII as `'x'`, otherwise hex.
fn describe_byte(byte: u8) -> String {
    if byte.is_ascii_graphic() || byte == b' ' {
        format!("'{}'", byte as char)
    } else {
        format!("byte 0x{byte:02x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::*;

    #[test]
    fn test_lexer() {
        let input = b"let a: int32 = b + c * (12 - _radu); // this is a comment
            return a + b;";

        use TokenKind::*;
        let ok = vec![
            Let,
            Ident("a".to_string()),
            Colon,
            Ident("int32".to_string()),
            Assign,
            Ident("b".to_string()),
            Plus,
            Ident("c".to_string()),
            Asterisk,
            LParen,
            Int("12".to_string()),
            Minus,
            Ident("_radu".to_string()),
            RParen,
            Semicolon,
            Return,
            Ident("a".to_string()),
            Plus,
            Ident("b".to_string()),
            Semicolon,
        ];

        let mut lexer = Lexer::new(input.to_vec());
        let mut out = vec![];

        let mut tok = lexer.next_token().unwrap();
        while tok.kind != Eof {
            out.push(tok.kind);
            tok = lexer.next_token().unwrap();
        }

        assert_eq!(ok, out);
    }

    #[test]
    fn string_escapes_are_decoded() {
        let mut lexer = Lexer::new(br#""a\n\x41\0\\\"""#.to_vec());

        assert_eq!(
            lexer.next_token().unwrap().kind,
            TokenKind::String("a\nA\0\\\"".to_string())
        );
        assert_eq!(lexer.next_token().unwrap().kind, TokenKind::Eof);
    }

    #[test]
    fn string_errors_are_reported() {
        let mut lexer = Lexer::new(b"\"unterminated".to_vec());
        let err = lexer.next_token().unwrap_err().to_string();
        assert!(err.contains("1:1"), "{err}");
        assert!(err.contains("unterminated string"), "{err}");

        let mut lexer = Lexer::new(b"\"a\\q\"".to_vec());
        let err = lexer.next_token().unwrap_err().to_string();
        assert!(err.contains("unknown escape"), "{err}");
    }

    #[test]
    fn integer_suffix_is_rejected() {
        let mut lexer = Lexer::new(b"123abc".to_vec());
        let err = lexer.next_token().unwrap_err().to_string();
        assert!(err.contains("invalid integer literal"), "{err}");
    }

    #[test]
    fn tokens_carry_line_and_column() {
        let source = b"let x = 1;\n  x";
        let mut lexer = Lexer::new(source.to_vec());

        let tokens: Vec<_> = std::iter::from_fn(|| {
            let tok = lexer.next_token().unwrap();
            if tok.kind == TokenKind::Eof {
                None
            } else {
                Some(tok)
            }
        })
        .collect();

        let last = tokens.last().unwrap();
        assert_eq!(last.kind, TokenKind::Ident("x".to_string()));
        assert_eq!((last.span.line, last.span.column), (2, 3));
    }

    #[test]
    fn repeated_comments_do_not_recurse() {
        let mut source = b"// comment\n".repeat(10_000);
        source.extend_from_slice(b"let");
        let mut lexer = Lexer::new(source);
        assert_eq!(lexer.next_token().unwrap().kind, TokenKind::Let);
    }
}
