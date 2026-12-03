use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_LOG_BYTES: u64 = 256 * 1024;
const MAX_DETAIL_CHARS: usize = 240;

struct DiagnosticSink {
    path: PathBuf,
    max_bytes: u64,
    lock: Mutex<()>,
}

static GLOBAL_SINK: OnceLock<DiagnosticSink> = OnceLock::new();

pub fn init(path: PathBuf) {
    let _ = GLOBAL_SINK.set(DiagnosticSink::new(path, MAX_LOG_BYTES));
}

pub fn record(category: &str, event: &str, detail: Option<&str>) {
    if let Some(sink) = GLOBAL_SINK.get() {
        sink.write_event(category, event, detail);
    }
}

fn sanitize_token(value: &str, limit: usize) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':' | ' ' | '/' | '=') {
                ch
            } else {
                ' '
            }
        })
        .take(limit)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn redacted_detail(raw: &str) -> String {
    let cleaned = sanitize_token(raw, MAX_DETAIL_CHARS);
    let lower = cleaned.to_ascii_lowercase();
    for needle in [
        "bearer ", "sk-", "ghp_", "gho_", "xoxb-", "api_key", "apikey", "password", "secret",
        "token=",
    ] {
        if lower.contains(needle) {
            return "[redacted]".into();
        }
    }
    cleaned
}

fn timestamp_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

fn rotated_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|value| value.to_os_string())
        .unwrap_or_else(|| "otto-diagnostics.log".into());
    name.push(".old");
    path.with_file_name(name)
}

impl DiagnosticSink {
    fn new(path: PathBuf, max_bytes: u64) -> Self {
        Self {
            path,
            max_bytes,
            lock: Mutex::new(()),
        }
    }

    fn write_event(&self, category: &str, event: &str, detail: Option<&str>) {
        let Ok(_guard) = self.lock.lock() else {
            return;
        };
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let cat = sanitize_token(category, 32);
        let evt = sanitize_token(event, 48);
        let line = match detail
            .map(redacted_detail)
            .filter(|value| !value.is_empty())
        {
            Some(extra) => format!("{} [{}] {} | {}\n", timestamp_ms(), cat, evt, extra),
            None => format!("{} [{}] {}\n", timestamp_ms(), cat, evt),
        };
        let current_len = fs::metadata(&self.path).map(|meta| meta.len()).unwrap_or(0);
        if current_len.saturating_add(line.len() as u64) > self.max_bytes {
            let backup = rotated_path(&self.path);
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(&self.path, &backup);
        }
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_log_path(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "otto-diag-test-{label}-{}-{}.log",
            std::process::id(),
            timestamp_ms()
        ))
    }

    #[test]
    fn redacts_secret_like_details_and_bounds_length() {
        assert_eq!(redacted_detail("Bearer abcdef123456"), "[redacted]");
        assert_eq!(redacted_detail("token=supersecret"), "[redacted]");
        assert_eq!(redacted_detail("sk-1234567890"), "[redacted]");
        let long = "a".repeat(400);
        assert_eq!(redacted_detail(&long).len(), MAX_DETAIL_CHARS);
    }

    #[test]
    fn rotates_single_backup_when_max_bytes_exceeded() {
        let path = temp_log_path("rotate");
        let backup = rotated_path(&path);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&backup);

        let sink = DiagnosticSink::new(path.clone(), 120);
        for index in 0..8 {
            sink.write_event(
                "lifecycle",
                "transition",
                Some(&format!("cycle={index} phase=restricted")),
            );
        }

        assert!(path.exists());
        assert!(backup.exists());
        assert!(fs::metadata(&path).unwrap().len() <= 120);
        let contents = fs::read_to_string(&path).unwrap();
        assert!(contents.contains("[lifecycle] transition"));

        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&backup);
    }
}
