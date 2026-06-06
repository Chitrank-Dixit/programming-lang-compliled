// file: src/sema.rs
use crate::ast::*;
use anyhow::{anyhow, Result};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Symbol {
    pub name: String,
    pub ty: Type,
    pub mutable: bool,
    pub is_const: bool,
}

#[derive(Debug, Default)]
pub struct Context {
    pub scopes: Vec<HashMap<String, Symbol>>, // stack of scopes
    pub structs: HashMap<String, StructDef>,
    pub functions: HashMap<String, Func>,
}

impl Context {
    pub fn new() -> Self {
        Self::default()
    }

    fn current_scope_mut(&mut self) -> &mut HashMap<String, Symbol> {
        self.scopes.last_mut().expect("no scope")
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn insert(&mut self, sym: Symbol) -> Result<()> {
        let scope = self.current_scope_mut();
        if scope.contains_key(&sym.name) {
            Err(anyhow!("duplicate definition of {}", sym.name))
        } else {
            scope.insert(sym.name.clone(), sym);
            Ok(())
        }
    }

    fn lookup(&self, name: &str) -> Option<Symbol> {
        for scope in self.scopes.iter().rev() {
            if let Some(sym) = scope.get(name) {
                return Some(sym.clone());
            }
        }
        None
    }
}

// Resolve top‑level declarations, build symbol tables, and infer types for let bindings.
pub fn resolve(ctx: &mut Context, items: &[TopLevel]) -> Result<()> {
    ctx.push_scope(); // global scope

    for item in items {
        match item {
            TopLevel::Import(_path) => {
                // MVP: ignore imports
            }
            TopLevel::Const(c) => {
                let ty = infer_expr_type(ctx, &c.init)?;
                let sym = Symbol {
                    name: c.name.0.clone(),
                    ty,
                    mutable: false,
                    is_const: true,
                };
                ctx.insert(sym)?;
            }
            TopLevel::Struct(s) => {
                ctx.structs.insert(s.name.0.clone(), s.clone());
            }
            TopLevel::Func(f) => {
                // Insert function signature first (allows recursion)
                let fn_sym = Symbol {
                    name: f.name.0.clone(),
                    ty: Type::Func(
                        f.params.iter().map(|(_, _, t)| t.clone()).collect(),
                        Box::new(f.ret.clone()),
                    ),
                    mutable: false,
                    is_const: false,
                };
                ctx.insert(fn_sym)?;
                ctx.functions.insert(f.name.0.clone(), f.clone());

                // Analyze function body in its own scope
                ctx.push_scope();
                for (mutability, param_name, param_ty) in &f.params {
                    let sym = Symbol {
                        name: param_name.0.clone(),
                        ty: param_ty.clone(),
                        mutable: *mutability,
                        is_const: false,
                    };
                    ctx.insert(sym)?;
                }
                analyze_block(ctx, &f.body)?;
                ctx.pop_scope();
            }
        }
    }

    ctx.pop_scope();
    Ok(())
}

fn analyze_block(ctx: &mut Context, stmt: &Stmt) -> Result<()> {
    match stmt {
        Stmt::Block(stmts) => {
            ctx.push_scope();
            for s in stmts {
                analyze_block(ctx, s)?;
            }
            ctx.pop_scope();
        }
        Stmt::Let { mutable, name, ty, init } => {
            let inferred = infer_expr_type(ctx, init)?;
            let final_ty = if let Some(ann) = ty {
                if *ann != inferred {
                    return Err(anyhow!("type annotation mismatch for {}", name.0));
                }
                ann.clone()
            } else {
                inferred
            };
            ctx.insert(Symbol {
                name: name.0.clone(),
                ty: final_ty,
                mutable: *mutable,
                is_const: false,
            })?;
        }
        Stmt::Const { name, init } => {
            let ty = infer_expr_type(ctx, init)?;
            ctx.insert(Symbol {
                name: name.0.clone(),
                ty,
                mutable: false,
                is_const: true,
            })?;
        }
        Stmt::Expr(e) => {
            infer_expr_type(ctx, e)?;
        }
        Stmt::Return(opt) => {
            if let Some(e) = opt {
                infer_expr_type(ctx, e)?;
            }
        }
        Stmt::If { cond, then_branch, else_branch } => {
            let cty = infer_expr_type(ctx, cond)?;
            if cty != Type::Bool { return Err(anyhow!("if condition must be bool")); }
            analyze_block(ctx, then_branch)?;
            if let Some(else_br) = else_branch { analyze_block(ctx, else_br)?; }
        }
        Stmt::For { init, cond, post, body } => {
            analyze_block(ctx, init)?;
            let cty = infer_expr_type(ctx, cond)?;
            if cty != Type::Bool { return Err(anyhow!("for condition must be bool")); }
            analyze_block(ctx, post)?;
            analyze_block(ctx, body)?;
        }
        Stmt::While { cond, body } => {
            let cty = infer_expr_type(ctx, cond)?;
            if cty != Type::Bool { return Err(anyhow!("while condition must be bool")); }
            analyze_block(ctx, body)?;
        }
    }
    Ok(())
}

// Very simple expression type inference (no generics yet)
fn infer_expr_type(ctx: &Context, expr: &Expr) -> Result<Type> {
    match expr {
        Expr::Literal(lit) => Ok(match lit {
            Literal::Int(_) => Type::Int,
            Literal::Float(_) => Type::Float,
            Literal::Bool(_) => Type::Bool,
            Literal::Char(_) => Type::Char,
            Literal::String(_) => Type::String,
        }),
        Expr::Ident(Ident(name)) => {
            ctx.lookup(name)
                .map(|sym| sym.ty)
                .ok_or_else(|| anyhow!("unknown identifier {}", name))
        }
        Expr::Binary { op, left, right } => {
            let lt = infer_expr_type(ctx, left)?;
            let rt = infer_expr_type(ctx, right)?;
            match op {
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => {
                    if lt == Type::Int && rt == Type::Int {
                        Ok(Type::Int)
                    } else if (lt == Type::Float && rt == Type::Float)
                        || (lt == Type::Int && rt == Type::Float)
                        || (lt == Type::Float && rt == Type::Int)
                    {
                        Ok(Type::Float)
                    } else {
                        Err(anyhow!("invalid operand types for arithmetic"))
                    }
                }
                BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                    if lt == rt { Ok(Type::Bool) } else { Err(anyhow!("type mismatch in comparison")) }
                }
                BinaryOp::And | BinaryOp::Or => {
                    if lt == Type::Bool && rt == Type::Bool { Ok(Type::Bool) } else { Err(anyhow!("logical operators require bool")) }
                }
            }
        }
        Expr::Unary { op, expr } => {
            let t = infer_expr_type(ctx, expr)?;
            match op {
                UnaryOp::Neg => {
                    if t == Type::Int || t == Type::Float { Ok(t) } else { Err(anyhow!("negation on non‑numeric")) }
                }
                UnaryOp::Not => {
                    if t == Type::Bool { Ok(Type::Bool) } else { Err(anyhow!("! operator on non‑bool")) }
                }
            }
        }
        Expr::Call { callee, args } => {
            let callee_ty = infer_expr_type(ctx, callee)?;
            match callee_ty {
                Type::Func(param_tys, ret_ty) => {
                    if param_tys.len() != args.len() {
                        return Err(anyhow!("function expects {} args, got {}", param_tys.len(), args.len()));
                    }
                    for (expected, arg) in param_tys.iter().zip(args) {
                        let at = infer_expr_type(ctx, arg)?;
                        if &at != expected { return Err(anyhow!("argument type mismatch")); }
                    }
                    Ok(*ret_ty)
                }
                _ => Err(anyhow!("attempt to call non‑function value")),
            }
        }
        Expr::Index { collection, index } => {
            let coll_ty = infer_expr_type(ctx, collection)?;
            let idx_ty = infer_expr_type(ctx, index)?;
            if idx_ty != Type::Int { return Err(anyhow!("slice/array index must be int")); }
            match coll_ty {
                Type::Array(elem, _) => Ok(*elem),
                Type::Slice(elem) => Ok(*elem),
                _ => Err(anyhow!("type not indexable")),
            }
        }
        Expr::Member { expr, field } => {
            let owner_ty = infer_expr_type(ctx, expr)?;
            match owner_ty {
                Type::Struct(name) => {
                    let struct_def = ctx.structs.get(&name).ok_or_else(|| anyhow!("unknown struct {}", name))?;
                    for (_, f_name, f_ty) in &struct_def.fields {
                        if f_name.0 == field.0 { return Ok(f_ty.clone()); }
                    }
                    Err(anyhow!("field {} not found on {}", field.0, name))
                }
                _ => Err(anyhow!("member access on non‑struct")),
            }
        }
        Expr::Cast { expr, ty } => {
            // unchecked cast for MVP
            infer_expr_type(ctx, expr)?;
            Ok(ty.clone())
        }
    }
}
