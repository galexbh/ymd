//! Asks about processes the tests leave behind, and ends them.

pub fn kill(pid: u32) {
    assert!(end(pid), "could not end {pid}");
}

/// Whether it was there to end.
pub fn end(pid: u32) -> bool {
    let pid = pid.to_string();
    let (tool, args) = if cfg!(windows) {
        ("taskkill", vec!["/F", "/PID", &pid])
    } else {
        ("kill", vec!["-9", &pid])
    };
    let out = std::process::Command::new(tool).args(args).output();
    out.unwrap().status.success()
}

pub fn is_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .output()
            .expect("tasklist");
        String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
    }
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}
