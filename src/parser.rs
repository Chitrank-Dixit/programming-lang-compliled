// file: src/parser.rs
use crate::lexer::{Token, TokenKind};
use crate::ast::*;
use anyhow::{anyhow, Result};

pub struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    pub fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }

    fn advance(&mut self) {
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
    }

    fn consume(&mut self, expected: TokenKind) -> Result<()> {
        if self.peek() == &expected {
            self.advance();
            Ok(())
        } else {
            Err(anyhow!("expected {:?}, found {:?}", expected, self.peek()))
        }
    }

    fn expect_ident(&mut self) -> Result<String> {
        match self.peek() {
            TokenKind::Ident(name) => {
                let s = name.clone();
                self.advance();
                Ok(s)
            }
            other => Err(anyhow!("expected identifier, found {:?}", other)),
        }
    }

    // --- entry point -------------------------------------------------
    pub fn parse_program(&mut self) -> Result<Vec<TopLevel>> {
        let mut items = Vec::new();
        while self.peek() != &TokenKind::Eof {
            match self.peek() {
                TokenKind::Import => items.push(TopLevel::Import(self.parse_import()?)),
                TokenKind::Const => items.push(TopLevel::Const(self.parse_const_decl()?)),
                TokenKind::Struct => items.push(TopLevel::Struct(self.parse_struct()?)),
                TokenKind::Func => items.push(TopLevel::Func(self.parse_func()?)),
                _ => return Err(anyhow!("unexpected token at top level: {:?}", self.peek())),
            }
        }
        Ok(items)
    }

    fn parse_import(&mut self) -> Result<String> {
        self.consume(TokenKind::Import)?;
        let path = match self.peek() {
            TokenKind::String(s) => s.clone(),
            _ => return Err(anyhow!("import expects a string literal")),
        };
        self.advance();
        self.consume(TokenKind::Semi)?;
        Ok(path)
    }

    fn parse_const_decl(&mut self) -> Result<ConstDecl> {
        self.consume(TokenKind::Const)?;
        let name = Ident(self.expect_ident()?);
        self.consume(TokenKind::Eq)?;
        let init = self.parse_expr()?;
        self.consume(TokenKind::Semi)?;
        Ok(ConstDecl { name, init })
    }

    fn parse_struct(&mut self) -> Result<StructDef> {
        self.consume(TokenKind::Struct)?;
        let name = Ident(self.expect_ident()?);
        self.consume(TokenKind::LBrace)?;
        let mut fields = Vec::new();
        while self.peek() != &TokenKind::RBrace {
            let mutable = matches!(self.peek(), TokenKind::Mut);
            if mutable { self.advance(); }
            let fname = Ident(self.expect_ident()?);
            self.consume(TokenKind::Colon)?;
            let ftype = self.parse_type()?;
            self.consume(TokenKind::Semi)?;
            fields.push((mutable, fname, ftype));
        }
        self.consume(TokenKind::RBrace)?;
        Ok(StructDef { name, fields })
    }

    fn parse_func(&mut self) -> Result<Func> {
        self.consume(TokenKind::Func)?;
        let name = Ident(self.expect_ident()?);
        self.consume(TokenKind::LParen)?;
        let params = self.parse_param_list()?;
        self.consume(TokenKind::RParen)?;
        let ret = if matches!(self.peek(), TokenKind::Arrow) {
            self.advance(); // consume ->
            self.parse_type()?
        } else {
            Type::Void
        };
        let body = self.parse_block()?;
        Ok(Func { name, params, ret, body })
    }

    fn parse_param_list(&mut self) -> Result<Vec<(bool, Ident, Type)>> {
        let mut list = Vec::new();
        if matches!(self.peek(), TokenKind::RParen) {
            return Ok(list);
        }
        loop {
            let mutable = matches!(self.peek(), TokenKind::Mut);
            if mutable { self.advance(); }
            let pname = Ident(self.expect_ident()?);
            self.consume(TokenKind::Colon)?;
            let ptype = self.parse_type()?;
            list.push((mutable, pname, ptype));
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
                continue;
            } else {
                break;
            }
        }
        Ok(list)
    }

    fn parse_type(&mut self) -> Result<Type> {
        match self.peek() {
            TokenKind::Ident(name) => {
                let base = match name.as_str() {
                    "int" => Type::Int,
                    "float" => Type::Float,
                    "bool" => Type::Bool,
                    "char" => Type::Char,
                    "string" => Type::String,
                    other => Type::Struct(other.clone()),
                };
                self.advance();
                // array or slice suffixes
                if matches!(self.peek(), TokenKind::LBracket) {
                    self.consume(TokenKind::LBracket)?;
                    // check for closing immediately -> slice
                    if matches!(self.peek(), TokenKind::RBracket) {
                        self.consume(TokenKind::RBracket)?;
                        Ok(Type::Slice(Box::new(base)))
                    } else {
                        // expect constant size
                        let size = match self.peek() {
                            TokenKind::Int(n) => {
                                let v = *n as usize;
                                self.advance();
                                v
                            }
                            _ => return Err(anyhow!("expected array size")),
                        };
                        self.consume(TokenKind::RBracket)?;
                        Ok(Type::Array(Box::new(base), size))
                    }
                } else {
                    Ok(base)
                }
            }
            _ => Err(anyhow!("unexpected token in type: {:?}".replace("{:?}", &format!("{:?}", self.peek())))),
        }
    }

    fn parse_block(&mut self) -> Result<Stmt> {
        self.consume(TokenKind::LBrace)?;
        let mut stmts = Vec::new();
        while self.peek() != &TokenKind::RBrace {
            stmts.push(self.parse_stmt()?);
        }
        self.consume(TokenKind::RBrace)?;
        Ok(Stmt::Block(stmts))
    }

    fn parse_stmt(&mut self) -> Result<Stmt> {
        match self.peek() {
            TokenKind::Let => self.parse_let(),
            TokenKind::Const => self.parse_const(),
            TokenKind::If => self.parse_if(),
            TokenKind::For => self.parse_for(),
            TokenKind::While => self.parse_while(),
            TokenKind::Return => self.parse_return(),
            TokenKind::LBrace => self.parse_block(),
            _ => {
                // Expression statement
                let expr = self.parse_expr()?;
                self.consume(TokenKind::Semi)?;
                Ok(Stmt::Expr(expr))
            }
        }
    }

    fn parse_let(&mut self) -> Result<Stmt> {
        self.consume(TokenKind::Let)?;
        let mutable = matches!(self.peek(), TokenKind::Mut);
        if mutable { self.advance(); }
        let name = Ident(self.expect_ident()?);
        let ty = if matches!(self.peek(), TokenKind::Colon) {
            self.consume(TokenKind::Colon)?;
            Some(self.parse_type()?)
        } else {
            None
        };
        self.consume(TokenKind::Eq)?;
        let init = self.parse_expr()?;
        self.consume(TokenKind::Semi)?;
        Ok(Stmt::Let { mutable, name, ty, init })
    }

    fn parse_const(&mut self) -> Result<Stmt> {
        self.consume(TokenKind::Const)?;
        let name = Ident(self.expect_ident()?);
        self.consume(TokenKind::Eq)?;
        let init = self.parse_expr()?;
        self.consume(TokenKind::Semi)?;
        Ok(Stmt::Const { name, init })
    }

    fn parse_if(&mut self) -> Result<Stmt> {
        self.consume(TokenKind::If)?;
        let cond = self.parse_expr()?;
        let then_branch = Box::new(self.parse_block()?);
        let else_branch = if matches!(self.peek(), TokenKind::Else) {
            self.consume(TokenKind::Else)?;
            Some(Box::new(self.parse_block()?))
        } else {
            None
        };
        Ok(Stmt::If { cond, then_branch, else_branch })
    }

    fn parse_for(&mut self) -> Result<Stmt> {
        self.consume(TokenKind::For)?;
        self.consume(TokenKind::LParen)?;
        let init = Box::new(self.parse_stmt()?);
        let cond = self.parse_expr()?;
        self.consume(TokenKind::Semi)?;
        let post = Box::new(self.parse_stmt()?);
        self.consume(TokenKind::RParen)?;
        let body = Box::new(self.parse_block()?);
        Ok(Stmt::For { init, cond, post, body })
    }

    fn parse_while(&mut self) -> Result<Stmt> {
        self.consume(TokenKind::While)?;
        let cond = self.parse_expr()?;
        let body = Box::new(self.parse_block()?);
        Ok(Stmt::While { cond, body })
    }

    fn parse_return(&mut self) -> Result<Stmt> {
        self.consume(TokenKind::Return)?;
        let expr = if matches!(self.peek(), TokenKind::Semi) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.consume(TokenKind::Semi)?;
        Ok(Stmt::Return(expr))
    }

    // -------------------- expressions --------------------
    fn parse_expr(&mut self) -> Result<Expr> {
        self.parse_logic_or()
    }

    fn parse_logic_or(&mut self) -> Result<Expr> {
        let mut expr = self.parse_logic_and()?;
        while matches!(self.peek(), TokenKind::OrOr) {
            self.consume(TokenKind::OrOr)?;
            let rhs = self.parse_logic_and()?;
            expr = Expr::Binary { op: BinaryOp::Or, left: Box::new(expr), right: Box::new(rhs) };
        }
        Ok(expr)
    }

    fn parse_logic_and(&mut self) -> Result<Expr> {
        let mut expr = self.parse_equality()?;
        while matches!(self.peek(), TokenKind::AndAnd) {
            self.consume(TokenKind::AndAnd)?;
            let rhs = self.parse_equality()?;
            expr = Expr::Binary { op: BinaryOp::And, left: Box::new(expr), right: Box::new(rhs) };
        }
        Ok(expr)
    }

    fn parse_equality(&mut self) -> Result<Expr> {
        let mut expr = self.parse_relational()?;
        loop {
            let op = match self.peek() {
                TokenKind::EqEq => BinaryOp::Eq,
                TokenKind::Neq => BinaryOp::Ne,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_relational()?;
            expr = Expr::Binary { op, left: Box::new(expr), right: Box::new(rhs) };
        }
        Ok(expr)
    }

    fn parse_relational(&mut self) -> Result<Expr> {
        let mut expr = self.parse_additive()?;
        loop {
            let op = match self.peek() {
                TokenKind::Lt => BinaryOp::Lt,
                TokenKind::Le => BinaryOp::Le,
                TokenKind::Gt => BinaryOp::Gt,
                TokenKind::Ge => BinaryOp::Ge,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_additive()?;
            expr = Expr::Binary { op, left: Box::new(expr), right: Box::new(rhs) };
        }
        Ok(expr)
    }

    fn parse_additive(&mut self) -> Result<Expr> {
        let mut expr = self.parse_muldiv()?;
        loop {
            let op = match self.peek() {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_muldiv()?;
            expr = Expr::Binary { op, left: Box::new(expr), right: Box::new(rhs) };
        }
        Ok(expr)
    }

    fn parse_muldiv(&mut self) -> Result<Expr> {
        let mut expr = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                TokenKind::Percent => BinaryOp::Mod,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_unary()?;
            expr = Expr::Binary { op, left: Box::new(expr), right: Box::new(rhs) };
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr> {
        match self.peek() {
            TokenKind::Minus => {
                self.consume(TokenKind::Minus)?;
                let e = self.parse_unary()?;
                Ok(Expr::Unary { op: UnaryOp::Neg, expr: Box::new(e) })
            }
            TokenKind::Not => {
                self.consume(TokenKind::Not)?;
                let e = self.parse_unary()?;
                Ok(Expr::Unary { op: UnaryOp::Not, expr: Box::new(e) })
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<Expr> {
        match self.peek() {
            TokenKind::Int(v) => {
                let val = *v;
                self.advance();
                Ok(Expr::Literal(Literal::Int(val)))
            }
            TokenKind::Float(v) => {
                let val = *v;
                self.advance();
                Ok(Expr::Literal(Literal::Float(val)))
            }
            TokenKind::Bool(v) => {
                let val = *v;
                self.advance();
                Ok(Expr::Literal(Literal::Bool(val)))
            }
            TokenKind::Char(c) => {
                let val = *c;
                self.advance();
                Ok(Expr::Literal(Literal::Char(val)))
            }
            TokenKind::String(s) => {
                let val = s.clone();
                self.advance();
                Ok(Expr::Literal(Literal::String(val)))
            }
            TokenKind::Ident(name) => {
                let ident = Ident(name.clone());
                self.advance();
                // could be call, member, index
                self.parse_postfix(Expr::Ident(ident))
            }
            TokenKind::LParen => {
                self.consume(TokenKind::LParen)?;
                let e = self.parse_expr()?;
                self.consume(TokenKind::RParen)?;
                Ok(e)
            }
            other => Err(anyhow!(format!("unexpected token in expression: {:?}", other))),
        }
    }

    fn parse_postfix(&mut self, base: Expr) -> Result<Expr> {
        let mut expr = base;
        loop {
            match self.peek() {
                TokenKind::LParen => {
                    // function call
                    self.consume(TokenKind::LParen)?;
                    let mut args = Vec::new();
                    if self.peek() != &TokenKind::RParen {
                        loop {
                            args.push(self.parse_expr()?);
                            if matches!(self.peek(), TokenKind::Comma) {
                                self.consume(TokenKind::Comma)?;
                            } else { break; }
                        }
                    }
                    self.consume(TokenKind::RParen)?;
                    expr = Expr::Call { callee: Box::new(expr), args };
                }
                TokenKind::LBracket => {
                    // indexing
                    self.consume(TokenKind::LBracket)?;
                    let idx = self.parse_expr()?;
                    self.consume(TokenKind::RBracket)?;
                    expr = Expr::Index { collection: Box::new(expr), index: Box::new(idx) };
                }
                TokenKind::Dot => {
                    self.consume(TokenKind::Dot)?;
                    let field = Ident(self.expect_ident()?);
                    expr = Expr::Member { expr: Box::new(expr), field };
                }
                _ => break,
            }
        }
        Ok(expr)
    }
}
