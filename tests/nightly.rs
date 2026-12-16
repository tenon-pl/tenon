//! Where a nightly toolchain is installed, the whole workspace checks on it without
//! `recursion_depth_exceeding_limit`: the proofs that the program's types are `Send` and `Sync`
//! stay within the default recursion limit, which is to become a hard error (rust-lang/rust#159228).

use std::process::Command;

#[test]
fn proofs_stay_within_the_recursion_limit() {
    let root = env!("CARGO_MANIFEST_DIR");
    let has_nightly = Command::new("rustup").args(["run", "nightly", "rustc", "--version"]).output().is_ok_and(|o| o.status.success());
    if !has_nightly {
        eprintln!("no nightly toolchain: the check is not run");
        return;
    }
    let out = Command::new("rustup")
        .args(["run", "nightly", "cargo", "check", "--workspace", "--all-targets", "--all-features", "--quiet"])
        .current_dir(root)
        .env("CARGO_TARGET_DIR", format!("{root}/target/nightly"))
        .env_remove("RUSTUP_TOOLCHAIN")
        .env_remove("RUSTFLAGS")
        .output()
        .expect("cargo runs");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("recursion_depth_exceeding_limit") && !err.contains("overflow evaluating"), "{err}");
    if !out.status.success() {
        eprintln!("the nightly check fails for another reason:\n{err}");
    }
}
