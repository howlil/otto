use super::LifecyclePhase;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const STORE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedLifecycleRecord {
    pub version: u32,
    pub phase: LifecyclePhase,
    pub reason: Option<String>,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedLifecycle {
    pub initial_phase: LifecyclePhase,
    pub reason: Option<String>,
    pub last_error: Option<String>,
    pub recovered_fail_safe: bool,
}

impl Default for LoadedLifecycle {
    fn default() -> Self {
        Self {
            initial_phase: LifecyclePhase::Normal,
            reason: None,
            last_error: None,
            recovered_fail_safe: false,
        }
    }
}

pub struct LifecycleStore {
    path: Option<PathBuf>,
    write_lock: Mutex<()>,
}

impl LifecycleStore {
    pub fn memory() -> Self {
        Self {
            path: None,
            write_lock: Mutex::new(()),
        }
    }

    pub fn file(path: PathBuf) -> Self {
        Self {
            path: Some(path),
            write_lock: Mutex::new(()),
        }
    }

    pub fn load(&self) -> LoadedLifecycle {
        let Some(path) = &self.path else {
            return LoadedLifecycle::default();
        };
        if !path.exists() {
            return LoadedLifecycle::default();
        }
        let raw = match fs::read_to_string(path) {
            Ok(content) => content,
            Err(_) => {
                return LoadedLifecycle {
                    initial_phase: LifecyclePhase::Restricted,
                    reason: Some("Fail-safe recovery from unreadable restricted state".into()),
                    last_error: Some(
                        "Persisted restricted-mode state could not be read. Otto started in restricted mode for safety."
                            .into(),
                    ),
                    recovered_fail_safe: true,
                };
            }
        };
        parse_persisted_state(&raw)
    }

    pub fn save(&self, phase: LifecyclePhase, reason: Option<&str>) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let _guard = self
            .write_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|_| "Could not create lifecycle state directory.".to_string())?;
        }
        let record = PersistedLifecycleRecord {
            version: STORE_VERSION,
            phase,
            reason: reason
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            updated_at_ms: now_millis(),
        };
        let serialized = serde_json::to_vec(&record)
            .map_err(|_| "Could not encode lifecycle state.".to_string())?;
        let temp_path = path.with_extension(format!("tmp.{}", std::process::id()));
        {
            let mut file = fs::File::create(&temp_path)
                .map_err(|_| "Could not write temporary lifecycle state.".to_string())?;
            file.write_all(&serialized)
                .map_err(|_| "Could not flush lifecycle state.".to_string())?;
            let _ = file.sync_all();
        }
        if fs::rename(&temp_path, path).is_err() {
            let _ = fs::remove_file(path);
            fs::rename(&temp_path, path)
                .map_err(|_| "Could not commit lifecycle state.".to_string())?;
        }
        Ok(())
    }
}

fn parse_persisted_state(raw: &str) -> LoadedLifecycle {
    let record = match serde_json::from_str::<PersistedLifecycleRecord>(raw) {
        Ok(value) if value.version == STORE_VERSION => value,
        _ => {
            return LoadedLifecycle {
                initial_phase: LifecyclePhase::Restricted,
                reason: Some("Fail-safe recovery from invalid restricted state".into()),
                last_error: Some(
                    "Persisted restricted-mode state was corrupted or incomplete. Otto started in restricted mode for safety."
                        .into(),
                ),
                recovered_fail_safe: true,
            };
        }
    };
    match record.phase {
        LifecyclePhase::Normal => LoadedLifecycle::default(),
        LifecyclePhase::Restricted => LoadedLifecycle {
            initial_phase: LifecyclePhase::Restricted,
            reason: record
                .reason
                .or_else(|| Some("Persisted restricted session".into())),
            last_error: None,
            recovered_fail_safe: true,
        },
        LifecyclePhase::EnteringRestricted
        | LifecyclePhase::Restoring
        | LifecyclePhase::Failed => LoadedLifecycle {
            initial_phase: LifecyclePhase::Restricted,
            reason: record
                .reason
                .or_else(|| Some("Recovered in restricted mode after interrupted transition".into())),
            last_error: Some(
                "A previous restricted-mode transition did not complete cleanly. Otto started in restricted mode until explicitly restored."
                    .into(),
            ),
            recovered_fail_safe: true,
        },
        LifecyclePhase::ShuttingDown => LoadedLifecycle::default(),
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store_path(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "otto-lifecycle-{label}-{}.json",
            now_millis() ^ u64::from(std::process::id())
        ))
    }

    #[test]
    fn missing_file_loads_normal() {
        let path = temp_store_path("missing");
        let _ = fs::remove_file(&path);
        let store = LifecycleStore::file(path);
        let loaded = store.load();
        assert_eq!(loaded.initial_phase, LifecyclePhase::Normal);
        assert!(!loaded.recovered_fail_safe);
    }

    #[test]
    fn corrupted_or_unknown_version_recovers_fail_safe_restricted() {
        let path = temp_store_path("corrupt");
        fs::write(&path, "{not valid json").unwrap();
        let store = LifecycleStore::file(path.clone());
        let loaded = store.load();
        assert_eq!(loaded.initial_phase, LifecyclePhase::Restricted);
        assert!(loaded.recovered_fail_safe);
        assert!(loaded.last_error.is_some());

        fs::write(
            &path,
            r#"{"version":99,"phase":"normal","reason":null,"updatedAtMs":1}"#,
        )
        .unwrap();
        let unknown = store.load();
        assert_eq!(unknown.initial_phase, LifecyclePhase::Restricted);
        assert!(unknown.recovered_fail_safe);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn interrupted_transitions_recover_into_restricted() {
        let path = temp_store_path("interrupted");
        let store = LifecycleStore::file(path.clone());
        for phase in [
            LifecyclePhase::EnteringRestricted,
            LifecyclePhase::Restricted,
            LifecyclePhase::Restoring,
            LifecyclePhase::Failed,
        ] {
            store.save(phase, Some("exam")).unwrap();
            let loaded = store.load();
            assert_eq!(loaded.initial_phase, LifecyclePhase::Restricted);
            assert!(loaded.recovered_fail_safe);
        }
        store.save(LifecyclePhase::Normal, None).unwrap();
        let normal = store.load();
        assert_eq!(normal.initial_phase, LifecyclePhase::Normal);
        assert!(!normal.recovered_fail_safe);
        let _ = fs::remove_file(&path);
    }
}
