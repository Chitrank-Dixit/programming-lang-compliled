// file: src/ir.rs
use crate::ast::*;
use crate::sema::Context;
use anyhow::{anyhow, Result};
use inkwell::{
    builder::Builder,
    context::Context as LlvmContext,
    module::Module,
    types::BasicTypeEnum,
    values::{BasicValueEnum, FunctionValue, PointerValue},
    OptimizationLevel,
};

pub struct IRGen<'a> {
    llvm_ctx: &'a LlvmContext,
    module: Module<'a>,
    builder: Builder<'a>,
    locals: std::collections::HashMap<String, PointerValue<'a>>, // name -> alloca pointer
}

pub fn generate_ir(ctx: &Context, items: &[TopLevel]) -> Result<Module> {
    let llvm_ctx = LlvmContext::create();
    let module = llvm_ctx.create_module("velo");
    let builder = llvm_ctx.create_builder();

    let mut gen = IRGen {
        llvm_ctx: &llvm_ctx,
        module,
        builder,
        locals: std::collections::HashMap::new(),
    };

    gen.declare_runtime();

    // generate all top‑level items
    for item in items {
        match item {
            TopLevel::Func(f) => gen.gen_func(f)?,
            TopLevel::Const(c) => {
                // compile‑time constants become global const vars
                let init = gen.gen_expr(&c.init)?;
                let ty = gen.llvm_type(&gen.infer_expr_type(&c.init)?)?; // deduce LLVM type from expr
                let global = gen.module.add_global(ty, None, &c.name.0);
                global.set_initializer(&init);
                global.set_constant(true);
            }
            TopLevel::Struct(_s) => {
                // structs are constructed lazily when referenced
            }
            TopLevel::Import(_path) => { /* ignore for MVP */ }
        }
    }

    Ok(gen.module)
}

impl<'a> IRGen<'a> {
    fn declare_runtime(&mut self) {
        // extern puts for println
        let void_ty = self.llvm_ctx.void_type();
        let i8ptr = self.llvm_ctx.i8_type().ptr_type(inkwell::AddressSpace::Generic);
        let puts_type = void_ty.fn_type(&[i8ptr.into()], false);
        self.module.add_function("puts", puts_type, None);
        // extern exit(int)
        let exit_type = void_ty.fn_type(&[self.llvm_ctx.i32_type().into()], false);
        self.module.add_function("exit", exit_type, None);
    }

    fn llvm_type(&self, ty: &Type) -> Result<BasicTypeEnum<'a>> {
        Ok(match ty {
            Type::Int => self.llvm_ctx.i64_type().into(),
            Type::Float => self.llvm_ctx.f64_type().into(),
            Type::Bool => self.llvm_ctx.bool_type().into(),
            Type::Char => self.llvm_ctx.i8_type().into(),
            Type::String => self.llvm_ctx.i8_type().ptr_type(inkwell::AddressSpace::Generic).into(),
            Type::Void => return Err(anyhow!("void has no basic type")),
            Type::Array(elem, size) => self.llvm_type(elem)?.array_type(*size as u32).as_basic_type_enum(),
            Type::Slice(elem) => {
                // slice = struct { ptr, len }
                let ptr_ty = self.llvm_type(elem)?.ptr_type(inkwell::AddressSpace::Generic);
                let len_ty = self.llvm_ctx.i64_type();
                self.llvm_ctx.struct_type(&[ptr_ty.into(), len_ty.into()], false).as_basic_type_enum()
            }
            Type::Struct(name) => {
                // find struct definition
                let struct_def = self
                    .module
                    .get_context()
                    .get_context(); // placeholder – details omitted for MVP
                // For MVP, treat struct as opaque pointer
                self.llvm_ctx.i8_type().ptr_type(inkwell::AddressSpace::Generic).into()
            }
            Type::Func(params, ret) => {
                let param_tys: Vec<BasicTypeEnum> = params.iter().map(|t| self.llvm_type(t).unwrap()).collect();
                let ret_ty = self.llvm_type(ret)?;
                ret_ty.fn_type(&param_tys.iter().map(|t| t.as_basic_type_enum()).collect::<Vec<_>>(), false).as_basic_type_enum()
            }
        })
    }

    fn gen_func(&mut self, func: &Func) -> Result<()> {
        let ret_ty = self.llvm_type(&func.ret)?;
        let param_tys: Vec<BasicTypeEnum> = func
            .params
            .iter()
            .map(|(_, _, t)| self.llvm_type(t).unwrap())
            .collect();
        let fn_type = ret_ty.fn_type(&param_tys.iter().map(|t| t.as_basic_type_enum()).collect::<Vec<_>>(), false);
        let function = self.module.add_function(&func.name.0, fn_type, None);

        // entry block
        let entry = self.llvm_ctx.append_basic_block(function, "entry");
        self.builder.position_at_end(entry);

        // allocate space for parameters
        self.locals.clear();
        for (i, (mutability, name, _)) in func.params.iter().enumerate() {
            let param = function.get_nth_param(i as u32).unwrap();
            param.set_name(&name.0);
            let alloca = self.builder.build_alloca(param.get_type(), &name.0);
            self.builder.build_store(alloca, param);
            self.locals.insert(name.0.clone(), alloca);
        }

        self.gen_stmt(&func.body)?;

        // ensure function ends with return
        if function.get_last_basic_block().unwrap().get_terminator().is_none() {
            if func.ret == Type::Void {
                self.builder.build_return(None);
            } else {
                let zero = ret_ty.const_zero();
                self.builder.build_return(Some(&zero));
            }
        }
        Ok(())
    }

    fn gen_stmt(&mut self, stmt: &Stmt) -> Result<()> {
        match stmt {
            Stmt::Block(stmts) => {
                self.builder.push_basic_block(); // new block for block
                for s in stmts { self.gen_stmt(s)?; }
                Ok(())
            }
            Stmt::Let { mutable, name, ty: _ty, init } => {
                let val = self.gen_expr(init)?;
                let alloca = self.builder.build_alloca(val.get_type(), &name.0);
                self.builder.build_store(alloca, val);
                self.locals.insert(name.0.clone(), alloca);
                Ok(())
            }
            Stmt::Const { .. } => Ok(()), // handled at top level
            Stmt::Expr(e) => { self.gen_expr(e).map(|_| ()); Ok(()) },
            Stmt::Return(opt) => {
                if let Some(e) = opt {
                    let v = self.gen_expr(e)?;
                    self.builder.build_return(Some(&v));
                } else {
                    self.builder.build_return(None);
                }
                Ok(())
            }
            Stmt::If { cond, then_branch, else_branch } => {
                let cond_val = self.gen_expr(cond)?;
                let zero = self.llvm_ctx.bool_type().const_int(0, false);
                let cond_bool = self.builder.build_int_compare(inkwell::IntPredicate::NE, cond_val.into_int_value(), zero, "ifcond");
                let then_bb = self.llvm_ctx.append_basic_block(self.builder.get_insert_block().unwrap().get_parent().unwrap(), "then");
                let else_bb = self.llvm_ctx.append_basic_block(self.builder.get_insert_block().unwrap().get_parent().unwrap(), "else");
                let merge_bb = self.llvm_ctx.append_basic_block(self.builder.get_insert_block().unwrap().get_parent().unwrap(), "ifcont");
                self.builder.build_conditional_branch(cond_bool, then_bb, else_bb);
                // then
                self.builder.position_at_end(then_bb);
                self.gen_stmt(then_branch)?;
                if self.builder.get_insert_block().unwrap().get_terminator().is_none() {
                    self.builder.build_unconditional_branch(merge_bb);
                }
                // else
                self.builder.position_at_end(else_bb);
                if let Some(else_br) = else_branch { self.gen_stmt(else_br)?; }
                if self.builder.get_insert_block().unwrap().get_terminator().is_none() {
                    self.builder.build_unconditional_branch(merge_bb);
                }
                self.builder.position_at_end(merge_bb);
                Ok(())
            }
            Stmt::For { init, cond, post, body } => {
                // translate to while‑style
                self.gen_stmt(init)?;
                let loop_bb = self.llvm_ctx.append_basic_block(self.builder.get_insert_block().unwrap().get_parent().unwrap(), "for.loop");
                let after_bb = self.llvm_ctx.append_basic_block(self.builder.get_insert_block().unwrap().get_parent().unwrap(), "for.after");
                self.builder.build_unconditional_branch(loop_bb);
                self.builder.position_at_end(loop_bb);
                let cond_val = self.gen_expr(cond)?;
                let zero = self.llvm_ctx.bool_type().const_int(0, false);
                let cond_bool = self.builder.build_int_compare(inkwell::IntPredicate::NE, cond_val.into_int_value(), zero, "forcond");
                let body_bb = self.llvm_ctx.append_basic_block(self.builder.get_insert_block().unwrap().get_parent().unwrap(), "for.body");
                self.builder.build_conditional_branch(cond_bool, body_bb, after_bb);
                // body
                self.builder.position_at_end(body_bb);
                self.gen_stmt(body)?;
                self.gen_stmt(post)?;
                self.builder.build_unconditional_branch(loop_bb);
                // after
                self.builder.position_at_end(after_bb);
                Ok(())
            }
            Stmt::While { cond, body } => {
                let cond_bb = self.llvm_ctx.append_basic_block(self.builder.get_insert_block().unwrap().get_parent().unwrap(), "while.cond");
                let body_bb = self.llvm_ctx.append_basic_block(self.builder.get_insert_block().unwrap().get_parent().unwrap(), "while.body");
                let after_bb = self.llvm_ctx.append_basic_block(self.builder.get_insert_block().unwrap().get_parent().unwrap(), "while.after");
                self.builder.build_unconditional_branch(cond_bb);
                // cond
                self.builder.position_at_end(cond_bb);
                let cond_val = self.gen_expr(cond)?;
                let zero = self.llvm_ctx.bool_type().const_int(0, false);
                let cond_bool = self.builder.build_int_compare(inkwell::IntPredicate::NE, cond_val.into_int_value(), zero, "whilecond");
                self.builder.build_conditional_branch(cond_bool, body_bb, after_bb);
                // body
                self.builder.position_at_end(body_bb);
                self.gen_stmt(body)?;
                if self.builder.get_insert_block().unwrap().get_terminator().is_none() {
                    self.builder.build_unconditional_branch(cond_bb);
                }
                // after
                self.builder.position_at_end(after_bb);
                Ok(())
            }
        }
    }

    fn gen_expr(&mut self, expr: &Expr) -> Result<BasicValueEnum<'a>> {
        match expr {
            Expr::Literal(l) => match l {
                Literal::Int(i) => Ok(self.llvm_ctx.i64_type().const_int(*i as u64, true).into()),
                Literal::Float(f) => Ok(self.llvm_ctx.f64_type().const_float(*f).into()),
                Literal::Bool(b) => Ok(self.llvm_ctx.bool_type().const_int(*b as u64, false).into()),
                Literal::Char(c) => Ok(self.llvm_ctx.i8_type().const_int(*c as u64, false).into()),
                Literal::String(s) => {
                    // create global C string
                    let c_str = std::ffi::CString::new(s.as_str())?;
                    let gv = self.module.add_global(
                        self.llvm_ctx.i8_type().array_type((c_str.as_bytes().len() + 1) as u32),
                        None,
                        "str_const",
                    );
                    gv.set_initializer(&self.llvm_ctx.i8_type().const_array(
                        &c_str.as_bytes().iter().map(|b| self.llvm_ctx.i8_type().const_int(*b as u64, false)).chain(std::iter::once(self.llvm_ctx.i8_type().const_int(0, false))).collect::<Vec<_>>(),
                    ));
                    let ptr = gv.as_pointer_value();
                    let gep = self.builder.build_in_bounds_gep(
                        ptr,
                        &[self.llvm_ctx.i32_type().const_int(0, false), self.llvm_ctx.i32_type().const_int(0, false)],
                        "cstr_ptr",
                    );
                    Ok(gep.into())
                }
            },
            Expr::Ident(Ident(name)) => {
                if let Some(ptr) = self.locals.get(name) {
                    Ok(self.builder.build_load(*ptr, name))
                } else {
                    Err(anyhow!("unknown variable {}", name))
                }
            }
            Expr::Binary { op, left, right } => {
                let l = self.gen_expr(left)?.into_int_value();
                let r = self.gen_expr(right)?.into_int_value();
                let result = match op {
                    BinaryOp::Add => self.builder.build_int_add(l, r, "addtmp"),
                    BinaryOp::Sub => self.builder.build_int_sub(l, r, "subtmp"),
                    BinaryOp::Mul => self.builder.build_int_mul(l, r, "multmp"),
                    BinaryOp::Div => self.builder.build_int_signed_div(l, r, "divtmp"),
                    BinaryOp::Mod => self.builder.build_int_signed_rem(l, r, "modtmp"),
                    BinaryOp::Eq => self.builder.build_int_compare(inkwell::IntPredicate::EQ, l, r, "eqtmp"),
                    BinaryOp::Ne => self.builder.build_int_compare(inkwell::IntPredicate::NE, l, r, "netmp"),
                    BinaryOp::Lt => self.builder.build_int_compare(inkwell::IntPredicate::SLT, l, r, "lttmp"),
                    BinaryOp::Le => self.builder.build_int_compare(inkwell::IntPredicate::SLE, l, r, "letmp"),
                    BinaryOp::Gt => self.builder.build_int_compare(inkwell::IntPredicate::SGT, l, r, "gttmp"),
                    BinaryOp::Ge => self.builder.build_int_compare(inkwell::IntPredicate::SGE, l, r, "getmp"),
                    BinaryOp::And => {
                        let a = self.builder.build_int_truncate(l, self.llvm_ctx.bool_type(), "andl");
                        let b = self.builder.build_int_truncate(r, self.llvm_ctx.bool_type(), "andr");
                        self.builder.build_and(a, b, "andtmp")
                    }
                    BinaryOp::Or => {
                        let a = self.builder.build_int_truncate(l, self.llvm_ctx.bool_type(), "orl");
                        let b = self.builder.build_int_truncate(r, self.llvm_ctx.bool_type(), "orr");
                        self.builder.build_or(a, b, "ortmp")
                    }
                };
                Ok(result.as_basic_value_enum())
            }
            Expr::Unary { op, expr } => {
                let v = self.gen_expr(expr)?.into_int_value();
                match op {
                    UnaryOp::Neg => Ok(self.builder.build_int_neg(v, "negtmp").as_basic_value_enum()),
                    UnaryOp::Not => {
                        let boolv = self.builder.build_int_truncate(v, self.llvm_ctx.bool_type(), "nottmp");
                        Ok(self.builder.build_not(boolv, "nottmp").as_basic_value_enum())
                    }
                }
            }
            Expr::Call { callee, args } => {
                let callee_val = self.gen_expr(callee)?;
                let fn_val = callee_val
                    .into_pointer_value()
                    .as_global_value()
                    .as_pointer_value()
                    .as_basic_value_enum()
                    .into_pointer_value()
                    .as_function_value();
                let mut arg_vals = Vec::new();
                for a in args { arg_vals.push(self.gen_expr(a)?); }
                let call = self.builder.build_call(fn_val, &arg_vals, "calltmp");
                Ok(call.try_as_basic_value().left().unwrap())
            }
            Expr::Index { collection, index } => {
                let coll = self.gen_expr(collection)?.into_pointer_value();
                let idx = self.gen_expr(index)?.into_int_value();
                let elem_ptr = unsafe { self.builder.build_in_bounds_gep(coll, &[idx], "elem_ptr") };
                Ok(self.builder.build_load(elem_ptr, "elem"))
            }
            Expr::Member { expr, field } => {
                // For MVP we treat structs as opaque pointers; member access not implemented yet.
                Err(anyhow!("member access not implemented in MVP"))
            }
            Expr::Cast { expr, ty } => {
                let val = self.gen_expr(expr)?;
                let target = self.llvm_type(ty)?;
                if val.get_type().is_int_type() && target.is_int_type() {
                    Ok(self.builder.build_int_cast(val.into_int_value(), target.into_int_type(), "casttmp").as_basic_value_enum())
                } else if val.get_type().is_float_type() && target.is_float_type() {
                    Ok(self.builder.build_float_cast(val.into_float_value(), target.into_float_type(), "casttmp").as_basic_value_enum())
                } else {
                    Err(anyhow!("unsupported cast"))
                }
            }
        }
    }

    fn infer_expr_type(&self, expr: &Expr) -> Result<Type> {
        // quick duplicate of sema inference – used for globals
        match expr {
            Expr::Literal(l) => Ok(match l {
                Literal::Int(_) => Type::Int,
                Literal::Float(_) => Type::Float,
                Literal::Bool(_) => Type::Bool,
                Literal::Char(_) => Type::Char,
                Literal::String(_) => Type::String,
            }),
            Expr::Ident(Ident(name)) => {
                // Not available here – assume int for demo
                Ok(Type::Int)
            }
            _ => Ok(Type::Int), // placeholder
        }
    }
}
