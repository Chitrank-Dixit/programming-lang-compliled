// file: src/lexer.rs
use anyhow::{anyhow, Result};
use lazy_static::lazy_static;
use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    // literals
    Int(i64),
    Float(f64),
    String(String),
    Char(char),
    Bool(bool),

    // identifiers & keywords
    Ident(String),
    // keywords
    Func, Let, Mut, Const, If, Else, For, While, Return,
    Import, Struct, True, False, As, Defer, Exit,

    // symbols
    LParen, RParen, LBrace, RBrace, LBracket, RBracket,
    Comma, Semi, Colon, Dot,
    Plus, Minus, Star, Slash, Percent,
    Eq, EqEq, Neq, Lt, Gt, Le, Ge,
    AndAnd, OrOr, Not, Arrow, // ->

    // end of file
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
    pub col: usize,
}

// Simple regex‑based lexer – sufficient for MVP
pub fn lex(src: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut line = 1usize;
    let mut col = 1usize;
    let mut chars = src.chars().peekable();

    while let Some(&c) = chars.peek() {
        // skip whitespace
        if c.is_whitespace() {
            if c == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
            chars.next();
            continue;
        }

        // comments
        if c == '/' {
            chars.next();
            if let Some(&next) = chars.peek() {
                if next == '/' {
                    // line comment
                    while let Some(ch) = chars.next() {
                        if ch == '\n' {
                            line += 1;
                            col = 1;
                            break;
                        }
                    }
                    continue;
                } else if next == '*' {
                    // block comment
                    chars.next(); // consume '*'
                    loop {
                        match chars.next() {
                            Some('*') => {
                                if let Some('/') = chars.peek() {
                                    chars.next(); // consume '/'
                                    break;
                                }
                            }
                            Some('\n') => {
                                line += 1;
                                col = 1;
                            }
                            Some(_) => {}
                            None => return Err(anyhow!("unterminated block comment")),
                        }
                    }
                    continue;
                } else {
                    // single '/' token
                    tokens.push(Token { kind: TokenKind::Slash, line, col });
                    col += 1;
                    continue;
                }
            }
        }

        // string literal
        if c == '"' {
            let start_col = col;
            chars.next(); // consume opening quote
            let mut s = String::new();
            while let Some(ch) = chars.next() {
                col += 1;
                if ch == '\\' {
                    // simple escape handling
                    if let Some(esc) = chars.next() {
                        match esc {
                            'n' => s.push('\n'),
                            'r' => s.push('\r'),
                            't' => s.push('\t'),
                            '\\' => s.push('\\'),
                            '"' => s.push('"'),
                            _ => s.push(esc),
                        }
                    }
                } else if ch == '"' {
                    break;
                } else {
                    s.push(ch);
                }
            }
            tokens.push(Token { kind: TokenKind::String(s), line, col: start_col });
            continue;
        }

        // numeric literals
        if c.is_ascii_digit() {
            let start_col = col;
            let mut num = String::new();
            while let Some(&d) = chars.peek() {
                if d.is_ascii_digit() || d == '_' {
                    num.push(d);
                    chars.next();
                    col += 1;
                } else {
                    break;
                }
            }
            // check for float point
            if let Some(&'.') = chars.peek() {
                num.push('.');
                chars.next();
                col += 1;
                while let Some(&d) = chars.peek() {
                    if d.is_ascii_digit() || d == '_' {
                        num.push(d);
                        chars.next();
                        col += 1;
                    } else {
                        break;
                    }
                }
                let val: f64 = num.replace('_', "").parse()?;
                tokens.push(Token { kind: TokenKind::Float(val), line, col: start_col });
            } else {
                let val: i64 = num.replace('_', "").parse()?;
                tokens.push(Token { kind: TokenKind::Int(val), line, col: start_col });
            }
            continue;
        }

        // identifiers / keywords
        if c.is_ascii_alphabetic() || c == '_' {
            let start_col = col;
            let mut ident = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    ident.push(ch);
                    chars.next();
                    col += 1;
                } else {
                    break;
                }
            }
            let kind = match ident.as_str() {
                "func" => TokenKind::Func,
                "let" => TokenKind::Let,
                "mut" => TokenKind::Mut,
                "const" => TokenKind::Const,
                "if" => TokenKind::If,
                "else" => TokenKind::Else,
                "for" => TokenKind::For,
                "while" => TokenKind::While,
                "return" => TokenKind::Return,
                "import" => TokenKind::Import,
                "struct" => TokenKind::Struct,
                "true" => TokenKind::Bool(true),
                "false" => TokenKind::Bool(false),
                "as" => TokenKind::As,
                "defer" => TokenKind::Defer,
                "exit" => TokenKind::Exit,
                _ => TokenKind::Ident(ident),
            };
            tokens.push(Token { kind, line, col: start_col });
            continue;
        }

        // punctuation & operators (try longest matches first)
        match c {
            '(' => { tokens.push(Token { kind: TokenKind::LParen, line, col }); col += 1; chars.next(); }
            ')' => { tokens.push(Token { kind: TokenKind::RParen, line, col }); col += 1; chars.next(); }
            '{' => { tokens.push(Token { kind: TokenKind::LBrace, line, col }); col += 1; chars.next(); }
            '}' => { tokens.push(Token { kind: TokenKind::RBrace, line, col }); col += 1; chars.next(); }
            '[' => { tokens.push(Token { kind: TokenKind::LBracket, line, col }); col += 1; chars.next(); }
            ']' => { tokens.push(Token { kind: TokenKind::RBracket, line, col }); col += 1; chars.next(); }
            ',' => { tokens.push(Token { kind: TokenKind::Comma, line, col }); col += 1; chars.next(); }
            ';' => { tokens.push(Token { kind: TokenKind::Semi, line, col }); col += 1; chars.next(); }
            ':' => {
                chars.next();
                tokens.push(Token { kind: TokenKind::Colon, line, col });
                col += 1;
            }
            '.' => { tokens.push(Token { kind: TokenKind::Dot, line, col }); col += 1; chars.next(); }
            '+' => { tokens.push(Token { kind: TokenKind::Plus, line, col }); col += 1; chars.next(); }
            '-' => {
                chars.next();
                if let Some(&'>') = chars.peek() {
                    chars.next();
                    tokens.push(Token { kind: TokenKind::Arrow, line, col });
                    col += 2;
                } else {
                    tokens.push(Token { kind: TokenKind::Minus, line, col });
                    col += 1;
                }
            }
            '*' => { tokens.push(Token { kind: TokenKind::Star, line, col }); col += 1; chars.next(); }
            '%' => { tokens.push(Token { kind: TokenKind::Percent, line, col }); col += 1; chars.next(); }
            '!' => {
                chars.next();
                if let Some(&'=') = chars.peek() {
                    chars.next();
                    tokens.push(Token { kind: TokenKind::Neq, line, col });
                    col += 2;
                } else {
                    tokens.push(Token { kind: TokenKind::Not, line, col });
                    col += 1;
                }
            }
            '&' => {
                chars.next();
                if let Some(&'&') = chars.peek() {
                    chars.next();
                    tokens.push(Token { kind: TokenKind::AndAnd, line, col });
                    col += 2;
                } else {
                    return Err(anyhow!("unexpected '&'"));
                }
            }
            '|' => {
                chars.next();
                if let Some(&'|') = chars.peek() {
                    chars.next();
                    tokens.push(Token { kind: TokenKind::OrOr, line, col });
                    col += 2;
                } else {
                    return Err(anyhow!("unexpected '|'"));
                }
            }
            '=' => {
                chars.next();
                if let Some(&'=') = chars.peek() {
                    chars.next();
                    tokens.push(Token { kind: TokenKind::EqEq, line, col });
                    col += 2;
                } else {
                    tokens.push(Token { kind: TokenKind::Eq, line, col });
                    col += 1;
                }
            }
            '<' => {
                chars.next();
                if let Some(&'=') = chars.peek() {
                    chars.next();
                    tokens.push(Token { kind: TokenKind::Le, line, col });
                    col += 2;
                } else {
                    tokens.push(Token { kind: TokenKind::Lt, line, col });
                    col += 1;
                }
            }
            '>' => {
                chars.next();
                if let Some(&'=') = chars.peek() {
                    chars.next();
                    tokens.push(Token { kind: TokenKind::Ge, line, col });
                    col += 2;
                } else {
                    tokens.push(Token { kind: TokenKind::Gt, line, col });
                    col += 1;
                }
            }
            _ => return Err(anyhow!(format!("unrecognized character '{}' at {}:{}", c, line, col))),
        }
    }

    tokens.push(Token { kind: TokenKind::Eof, line, col });
    Ok(tokens)
}
