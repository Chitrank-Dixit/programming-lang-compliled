// file: src/typechecker.rs
use crate::ast::*;
use crate::sema::Context;
use anyhow::{anyhow, Result};

// For the MVP the heavy lifting is already done in `sema::resolve`. This module
// validates a few extra constraints such as ensuring every non‑void function
// has a return statement on all control‑flow paths (a simple heuristic).

pub fn check(ctx: &mut Context, items: &[TopLevel]) -> Result<()> {
    for func in ctx.functions.values() {
        if func.ret != Type::Void {
            // Very naive: look at the last statement of the function body.
            if let Stmt::Block(stmts) = &func.body {
                if let Some(last) = stmts.last() {
                    if !matches!(last, Stmt::Return(_)) {
                        return Err(anyhow!(
                            "function {} may exit without returning a value",
                            func.name.0
                        ));
                    }
                } else {
                    return Err(anyhow!("empty function body for {}", func.name.0));
                }
            }
        }
    }
    Ok(())
}
