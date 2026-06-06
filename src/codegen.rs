// file: src/codegen.rs
use anyhow::{anyhow, Result};
use inkwell::targets::{InitializationConfig, RelocMode, CodeModel, FileType, Target, TargetMachine, TargetTriple};
use inkwell::module::Module;
use std::path::Path;

pub fn emit_binary(module: &Module, out_path: &Path) -> Result<()> {
    // Initialise LLVM targets
    Target::initialize_all(&InitializationConfig::default());

    let target_triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&target_triple)?;
    let cpu = "generic";
    let features = "";
    let opt_level = inkwell::OptimizationLevel::Default;
    let reloc_mode = RelocMode::PIC;
    let code_model = CodeModel::Default;

    let target_machine = target
        .create_target_machine(
            &target_triple,
            cpu,
            features,
            opt_level,
            reloc_mode,
            code_model,
        )
        .ok_or_else(|| anyhow!("could not create target machine"))?;

    // Write object file
    let obj_path = out_path.with_extension("o");
    target_machine.write_to_file(module, FileType::Object, &obj_path)?;

    // Link with system C compiler (clang) to produce final executable
    let status = std::process::Command::new("clang")
        .arg(&obj_path)
        .arg("-o")
        .arg(out_path)
        .status()?;
    if !status.success() {
        return Err(anyhow!("linker failed"));
    }

    // Clean up temporary object file
    let _ = std::fs::remove_file(obj_path);
    Ok(())
}
