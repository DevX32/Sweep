pub(crate) fn log_path() -> std::path::PathBuf {
    std::env::temp_dir().join("sweep-log.txt")
}
pub(crate) fn load_logs() -> Vec<String> {
    std::fs::read_to_string(log_path())
        .unwrap_or_default()
        .lines()
        .rev()
        .take(200)
        .map(|s| s.to_string())
        .collect()
}
pub(crate) fn load_backups() -> Vec<String> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("sweep-backup-") && name.ends_with(".reg") {
                out.push(e.path().to_string_lossy().to_string());
            }
        }
    }
    out.sort();
    out.reverse();
    out.truncate(200);
    out
}
pub(crate) fn append_log(msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let _ = writeln!(f, "[{}] {}", chrono_like_now(), msg);
    }
}
pub(crate) fn chrono_like_now() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{}", now)
}
