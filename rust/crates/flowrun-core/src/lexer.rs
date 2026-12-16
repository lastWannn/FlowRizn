//! Expression lexer, ported from `parse/lexer.scala`.
//!
//! Behaviour is deliberately identical to the Scala implementation, including
//! its quirks:
//! - a bare `=` is an error ("Expected '==' but found '='"),
//! - `&` and `|` must be doubled,
//! - string literals have no escape handling (a `\` is a literal character),
//! - a trailing `.` without digits is an error,
//! - identifiers are ASCII letters followed by letters or digits.
//!
//! `pos` is the byte offset of the token start, matching `Token.pos`.

use std::fmt;

use crate::errors::FlowRunError;

/// Token kinds, mirroring `Token.Type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenType {
    Integer,
    Real,
    String,
    Identifier,
    True,
    False,
    Plus,
    Minus,
    Times,
    Div,
    Mod,
    Gt,
    GtEq,
    Lt,
    LtEq,
    EqualsEquals,
    Not,
    NotEquals,
    And,
    Or,
    LeftParen,
    RightParen,
    LeftBracket,
    RightBracket,
    Comma,
    Dot,
    Eof,
}

impl fmt::Display for TokenType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Names match the Scala enum `toString`, used in parser error text.
        let s = match self {
            TokenType::Integer => "Integer",
            TokenType::Real => "Real",
            TokenType::String => "String",
            TokenType::Identifier => "Identifier",
            TokenType::True => "True",
            TokenType::False => "False",
            TokenType::Plus => "Plus",
            TokenType::Minus => "Minus",
            TokenType::Times => "Times",
            TokenType::Div => "Div",
            TokenType::Mod => "Mod",
            TokenType::Gt => "Gt",
            TokenType::GtEq => "GtEq",
            TokenType::Lt => "Lt",
            TokenType::LtEq => "LtEq",
            TokenType::EqualsEquals => "EqualsEquals",
            TokenType::Not => "Not",
            TokenType::NotEquals => "NotEquals",
            TokenType::And => "And",
            TokenType::Or => "Or",
            TokenType::LeftParen => "LeftParen",
            TokenType::RightParen => "RightParen",
            TokenType::LeftBracket => "LeftBracket",
            TokenType::RightBracket => "RightBracket",
            TokenType::Comma => "Comma",
            TokenType::Dot => "Dot",
            TokenType::Eof => "EOF",
        };
        f.write_str(s)
    }
}

/// A lexed token: `Token(tpe, text, pos)` in the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub tpe: TokenType,
    pub text: String,
    pub pos: usize,
}

impl Token {
    fn new(tpe: TokenType, text: impl Into<String>, pos: usize) -> Self {
        Self {
            tpe,
            text: text.into(),
            pos,
        }
    }
}

/// Lex `input` into tokens, always ending with an `Eof` token.
///
/// The returned error is [`FlowRunError::Expr`] carrying the message shape the
/// Scala `LexException` produced, except the node id, which the caller adds.
pub fn lex(input: &str) -> Result<Vec<Token>, FlowRunError> {
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut tokens: Vec<Token> = Vec::new();
    let mut i = 0usize;

    let err = |msg: String, pos: usize| -> FlowRunError {
        let where_ = if pos >= len.saturating_sub(1) {
            "end of input".to_string()
        } else {
            format!("index {pos}")
        };
        FlowRunError::Expr(format!("{msg} at {where_}"))
    };

    while i < len {
        let pos = i;
        let c = chars[i];

        if c.is_whitespace() {
            i += 1;
            continue;
        }

        let single = match c {
            '(' => Some(TokenType::LeftParen),
            ')' => Some(TokenType::RightParen),
            '[' => Some(TokenType::LeftBracket),
            ']' => Some(TokenType::RightBracket),
            ',' => Some(TokenType::Comma),
            '.' => Some(TokenType::Dot),
            '+' => Some(TokenType::Plus),
            '-' => Some(TokenType::Minus),
            '*' => Some(TokenType::Times),
            '/' => Some(TokenType::Div),
            '%' => Some(TokenType::Mod),
            _ => None,
        };
        if let Some(tpe) = single {
            tokens.push(Token::new(tpe, c.to_string(), pos));
            i += 1;
            continue;
        }

        let next_is = |idx: usize, ch: char| -> bool { chars.get(idx).is_some_and(|&x| x == ch) };

        match c {
            '!' => {
                if next_is(i + 1, '=') {
                    tokens.push(Token::new(TokenType::NotEquals, "!=", pos));
                    i += 2;
                } else {
                    tokens.push(Token::new(TokenType::Not, "!", pos));
                    i += 1;
                }
            }
            '<' => {
                if next_is(i + 1, '=') {
                    tokens.push(Token::new(TokenType::LtEq, "<=", pos));
                    i += 2;
                } else {
                    tokens.push(Token::new(TokenType::Lt, "<", pos));
                    i += 1;
                }
            }
            '>' => {
                if next_is(i + 1, '=') {
                    tokens.push(Token::new(TokenType::GtEq, ">=", pos));
                    i += 2;
                } else {
                    tokens.push(Token::new(TokenType::Gt, ">", pos));
                    i += 1;
                }
            }
            '=' => {
                if next_is(i + 1, '=') {
                    tokens.push(Token::new(TokenType::EqualsEquals, "==", pos));
                    i += 2;
                } else {
                    return Err(err("Expected '==' but found '='".into(), i));
                }
            }
            '&' => {
                if next_is(i + 1, '&') {
                    tokens.push(Token::new(TokenType::And, "&&", pos));
                    i += 2;
                } else {
                    return Err(err("Expected '&&' but found '&'".into(), i));
                }
            }
            '|' => {
                if next_is(i + 1, '|') {
                    tokens.push(Token::new(TokenType::Or, "||", pos));
                    i += 2;
                } else {
                    return Err(err("Expected '||' but found '|'".into(), i));
                }
            }
            _ if c.is_ascii_digit() => {
                let mut text = String::new();
                while i < len && chars[i].is_ascii_digit() {
                    text.push(chars[i]);
                    i += 1;
                }
                if i < len && chars[i] == '.' {
                    text.push('.');
                    i += 1;
                    if i < len && !chars[i].is_ascii_digit() {
                        return Err(err(format!("Expected digits but found '{}'", chars[i]), i));
                    }
                    while i < len && chars[i].is_ascii_digit() {
                        text.push(chars[i]);
                        i += 1;
                    }
                    tokens.push(Token::new(TokenType::Real, text, pos));
                } else {
                    tokens.push(Token::new(TokenType::Integer, text, pos));
                }
            }
            _ if c.is_alphabetic() => {
                let mut text = String::new();
                while i < len && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    text.push(chars[i]);
                    i += 1;
                }
                let tpe = match text.as_str() {
                    "true" => TokenType::True,
                    "false" => TokenType::False,
                    _ => TokenType::Identifier,
                };
                let text = match tpe {
                    TokenType::True => "true".to_string(),
                    TokenType::False => "false".to_string(),
                    _ => text,
                };
                tokens.push(Token::new(tpe, text, pos));
            }
            '"' => {
                i += 1;
                let mut text = String::new();
                while i < len && chars[i] != '"' {
                    text.push(chars[i]);
                    i += 1;
                }
                if i == len {
                    return Err(err("Unclosed string. Expected '\"'".into(), i));
                }
                tokens.push(Token::new(TokenType::String, text, pos));
                i += 1; // closing quote
            }
            other => {
                return Err(err(format!("Unknown symbol '{other}'"), pos));
            }
        }
    }

    tokens.push(Token::new(TokenType::Eof, "<EOF>", i));
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(input: &str) -> Vec<TokenType> {
        lex(input).unwrap().into_iter().map(|t| t.tpe).collect()
    }

    #[test]
    fn lexes_arithmetic_precedence_shape() {
        assert_eq!(
            types("1 + 2 * 3.5"),
            vec![
                TokenType::Integer,
                TokenType::Plus,
                TokenType::Integer,
                TokenType::Times,
                TokenType::Real,
                TokenType::Eof
            ]
        );
    }

    #[test]
    fn lexes_comparison_and_boolean_operators() {
        assert_eq!(
            types("a >= 1 && b != \"x\" || !c"),
            vec![
                TokenType::Identifier,
                TokenType::GtEq,
                TokenType::Integer,
                TokenType::And,
                TokenType::Identifier,
                TokenType::NotEquals,
                TokenType::String,
                TokenType::Or,
                TokenType::Not,
                TokenType::Identifier,
                TokenType::Eof
            ]
        );
    }

    #[test]
    fn positions_are_byte_offsets_of_token_start() {
        let toks = lex("ab + 12").unwrap();
        assert_eq!(toks[0].pos, 0);
        assert_eq!(toks[1].pos, 3);
        assert_eq!(toks[2].pos, 5);
        assert_eq!(toks[3].tpe, TokenType::Eof);
        assert_eq!(toks[3].pos, 7);
    }

    #[test]
    fn strings_have_no_escape_handling() {
        let toks = lex(r#""a\b""#).unwrap();
        assert_eq!(toks[0].tpe, TokenType::String);
        assert_eq!(toks[0].text, r"a\b");
    }

    #[test]
    fn rejects_single_equals() {
        let e = lex("a = 1").unwrap_err();
        assert_eq!(
            e.to_string(),
            "Invalid expression: Expected '==' but found '=' at index 2"
        );
    }

    #[test]
    fn rejects_unclosed_string() {
        let e = lex("\"abc").unwrap_err();
        assert!(e.to_string().contains("Unclosed string"));
    }

    #[test]
    fn rejects_trailing_dot() {
        let e = lex("1.a").unwrap_err();
        assert!(e.to_string().contains("Expected digits but found 'a'"));
    }
}
