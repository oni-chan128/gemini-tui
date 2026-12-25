use std::process::Command;

pub struct GitInfo {
    pub branch: Option<String>,
    pub cwd_label: String,
}

pub fn detect_git_info() -> GitInfo {
    let cwd_label = std::env::current_dir()
        .ok()
        .map(|p| {
            let s = p.display().to_string();
            if let Ok(home) = std::env::var("HOME") {
                if !home.is_empty() && s.starts_with(&home) {
                    return format!("~{}", &s[home.len()..]);
                }
            }
            s
        })
        .unwrap_or_else(|| ".".to_string());

    let branch = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    GitInfo { branch, cwd_label }
}
