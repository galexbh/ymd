//! Runs one test of the current binary in a process of its own, with other environment variables.
//! Changing them in this process (`std::env::set_var`) is unsound while other threads read them,
//! and edition 2024 makes it `unsafe`.

use std::ffi::OsStr;
use std::process::Command;

/// The child prints it last: without its environment it returns early, which also "passes".
pub const DONE: &str = "child test done";

/// Runs the ignored test `name` with `vars` set and checks that it ran to the end and passed.
pub fn run_test_with_env(name: &str, vars: &[(&str, &OsStr)]) {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--ignored", "--nocapture"])
        .envs(vars.iter().copied())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains(DONE),
        "{name} failed:\n{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
