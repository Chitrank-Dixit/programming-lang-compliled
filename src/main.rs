// file: src/main.rs
use clap::{Parser, Subcommand};
use std::path::PathBuf;

mod lexer;
mod parser;
mod ast;
mod sema;
mod typechecker;
mod ir;
mod codegen;
mod diagnostics;

#[derive(Parser)]
#[command(name = "veloc")]
#[command(author = "Antigravity <you@example.com>")]
#[command(version)]
#[command(about = "Velo language compiler")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Compile a Velo source file
    Build {
        /// Input *.velo source file
        #[arg(value_name = "FILE")]
        input: PathBuf,
        /// Output binary name (optional)
        #[arg(short, long, value_name = "OUT")]
        out: Option<PathBuf>,
    },

    /// Run a Velo program (build + exec)
    Run {
        #[arg(value_name = "FILE")]
        input: PathBuf,
    },

    /// Print the language version
    Version,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Build { input, out } => {
            let src = std::fs::read_to_string(&input)?;
            let tokens = lexer::lex(&src)?;
            let mut parser = parser::Parser::new(&tokens);
            let ast = parser.parse_program()?;
            let mut ctx = sema::Context::new();
            sema::resolve(&mut ctx, &ast)?;
            typechecker::check(&mut ctx, &ast)?;
            let llvm_mod = ir::generate_ir(&ctx, &ast)?;
            let out_path = out.unwrap_or_else(|| {
                let mut p = input.clone();
                p.set_extension(std::env::consts::EXE_SUFFIX);
                p
            });
            codegen::emit_binary(&llvm_mod, &out_path)?;
            println!("Built {}", out_path.display());
        }
        Commands::Run { input } => {
            // Build first, then exec
            let src = std::fs::read_to_string(&input)?;
            let tokens = lexer::lex(&src)?;
            let mut parser = parser::Parser::new(&tokens);
            let ast = parser.parse_program()?;
            let mut ctx = sema::Context::new();
            sema::resolve(&mut ctx, &ast)?;
            typechecker::check(&mut ctx, &ast)?;
            let llvm_mod = ir::generate_ir(&ctx, &ast)?;
            let exe = std::env::temp_dir().join("velo_tmp_exe");
            codegen::emit_binary(&llvm_mod, &exe)?;
            // Exec
            std::process::Command::new(&exe).status()?;
        }
        Commands::Version => {
            println!("Velo compiler version {}", env!("CARGO_PKG_VERSION"));
        }
    }

    Ok(())
}
