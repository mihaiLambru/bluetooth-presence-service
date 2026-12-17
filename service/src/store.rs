use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::model::ScanPreset;

/// Runtime state that must survive restarts: the stable service id (used by Home
/// Assistant as the config entry unique id), settings changed from Home
/// Assistant and a generated API key.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Persisted {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub preset: Option<ScanPreset>,
    #[serde(default)]
    pub scan_timeout: Option<u32>,
    #[serde(default)]
    pub api_key: Option<String>,
}

pub struct Store {
    path: PathBuf,
    data: Mutex<Persisted>,
}

impl Store {
    /// Opens (or creates) `<dir>/state.json`. Guarantees that `id` is set.
    pub fn open(dir: &Path) -> Result<Store> {
        fs::create_dir_all(dir)
            .with_context(|| format!("cannot create data directory {}", dir.display()))?;
        let path = dir.join("state.json");

        let existed = path.exists();
        let mut data = if existed {
            let raw = fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            serde_json::from_str(&raw)
                .with_context(|| format!("{} is not valid, fix or delete it", path.display()))?
        } else {
            Persisted::default()
        };

        let mut dirty = !existed;
        if data.id.is_none() {
            data.id = Some(Uuid::new_v4().to_string());
            dirty = true;
        }

        let store = Store {
            path,
            data: Mutex::new(data.clone()),
        };
        if dirty {
            store.write(&data)?;
        }
        Ok(store)
    }

    pub fn snapshot(&self) -> Persisted {
        self.lock().clone()
    }

    /// Applies `change` and writes the result to disk atomically.
    pub fn update(&self, change: impl FnOnce(&mut Persisted)) -> Result<()> {
        let mut data = self.lock();
        change(&mut data);
        self.write(&data)
    }

    fn lock(&self) -> MutexGuard<'_, Persisted> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self, data: &Persisted) -> Result<()> {
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(data)?)
            .with_context(|| format!("cannot write {}", tmp.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // The file may hold the API key.
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
        }
        fs::rename(&tmp, &self.path)
            .with_context(|| format!("cannot replace {}", self.path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_a_stable_id() {
        let dir = tempfile::tempdir().unwrap();
        let first = Store::open(dir.path()).unwrap().snapshot();
        let second = Store::open(dir.path()).unwrap().snapshot();
        assert!(first.id.is_some());
        assert_eq!(first.id, second.id);
    }

    #[test]
    fn persists_updates() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store
            .update(|p| {
                p.preset = Some(ScanPreset::Rarely);
                p.scan_timeout = Some(120);
            })
            .unwrap();

        let reopened = Store::open(dir.path()).unwrap().snapshot();
        assert_eq!(reopened.preset, Some(ScanPreset::Rarely));
        assert_eq!(reopened.scan_timeout, Some(120));
    }

    #[test]
    fn rejects_a_corrupt_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("state.json"), "{ nope").unwrap();
        assert!(Store::open(dir.path()).is_err());
    }
}
