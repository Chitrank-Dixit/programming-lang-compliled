// file: tests/unit_lexer.rs
use velo::lexer::{lex, TokenKind};

#[test]
fn test_simple_int() {
    let src = "42";
    let toks = lex(src).expect("lex failed");
    assert_eq!(toks.len(), 2); // token + EOF
    assert_eq!(toks[0].kind, TokenKind::Int(42));
}

#[test]
fn test_identifier_and_keywords() {
    let src = "let func if true false";
    let toks = lex(src).expect("lex failed");
    let expected = vec![
        TokenKind::Let,
        TokenKind::Ident("func".to_string()),
        TokenKind::If,
        TokenKind::Bool(true),
        TokenKind::Bool(false),
        TokenKind::Eof,
    ];
    let kinds: Vec<_> = toks.iter().map(|t| t.kind.clone()).collect();
    // compare first 5 tokens; ignore possible whitespace tokens (lexer skips)
    assert_eq!(&kinds[..5], &expected[..5]);
}
