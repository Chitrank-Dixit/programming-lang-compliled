// file: tests/functional_build.rs
use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn test_build_and_run_simple_program() {
    // Create a temporary directory for the source file and output binary
    let dir = tempdir().expect("tempdir");
    let src_path = dir.path().join("hello.velo");
    // Minimal Velo program – empty main function
    let src = r#"func main() -> int { return 0; }"#;
    fs::write(&src_path, src).expect("write src");

    // Invoke the compiler (cargo run) to build the program
    let out_path = dir.path().join("hello_exe");
    Command::cargo_bin("veloc")
        .expect("binary exists")
        .args(&["build", src_path.to_str().unwrap(), "-o", out_path.to_str().unwrap()])
        .assert()
        .success();

    // The generated binary should exist and be executable
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = fs::metadata(&out_path).expect("metadata");
        assert!(meta.permissions().mode() & 0o111 != 0, "binary is executable");
    }

    // Run the produced binary and expect exit code 0
    Command::new(&out_path)
        .assert()
        .success();
}
