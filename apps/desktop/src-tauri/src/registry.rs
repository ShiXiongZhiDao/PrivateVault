use std::fs;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vault_core::{VaultError, VaultResult, random_hex};

/// 保险箱注册表条目：只含元数据，不含密钥材料。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryEntry {
    pub vault_id: String,
    pub name: String,
    pub path: String,
    pub created_at: i64,
    pub last_used_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegistryFile {
    entries: Vec<RegistryEntry>,
}

/// 保险箱注册表（明文索引，vaults.json）。
pub struct VaultRegistry {
    path: PathBuf,
}

impl VaultRegistry {
    pub fn open(path: PathBuf) -> Self {
        Self { path }
    }

    /// 读取注册表；文件缺失或 JSON 损坏时以空注册表兜底。
    pub fn load(&self) -> Vec<RegistryEntry> {
        fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<RegistryFile>(&bytes).ok())
            .map(|file| file.entries)
            .unwrap_or_default()
    }

    /// 原子写入注册表：临时文件 + rename，避免半截文件。
    pub fn save(&self, entries: &[RegistryEntry]) -> VaultResult<()> {
        let bytes = serde_json::to_vec_pretty(&RegistryFile {
            entries: entries.to_vec(),
        })
        .map_err(|_| VaultError::ResourceExhausted)?;
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        let filename = self
            .path
            .file_name()
            .ok_or(VaultError::InvalidInput("invalid registry path"))?;
        let (temp_path, mut file) = loop {
            let suffix = random_hex::<16>()?;
            let temp_path = parent.join(format!(".{}.{}.tmp", filename.to_string_lossy(), suffix));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_path)
            {
                Ok(file) => break (temp_path, file),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(VaultError::from(error)),
            }
        };
        let write_result = (|| -> VaultResult<()> {
            file.write_all(&bytes).map_err(VaultError::from)?;
            file.sync_all().map_err(VaultError::from)?;
            fs::rename(&temp_path, &self.path).map_err(VaultError::from)
        })();
        if write_result.is_err() {
            let _ = fs::remove_file(&temp_path);
        }
        write_result
    }

    /// 按路径匹配插入或更新条目（同一路径不产生重复条目）。
    pub fn upsert(entries: &mut Vec<RegistryEntry>, entry: RegistryEntry) {
        if let Some(existing) = entries.iter_mut().find(|e| e.path == entry.path) {
            *existing = entry;
        } else {
            entries.push(entry);
        }
    }

    /// 按路径移除条目；返回是否移除成功。
    pub fn remove_by_path(entries: &mut Vec<RegistryEntry>, path: &str) -> bool {
        let before = entries.len();
        entries.retain(|e| e.path != path);
        entries.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_loads_empty() {
        let registry = VaultRegistry::open(PathBuf::from("N:\\nonexistent\\vaults.json"));
        assert!(registry.load().is_empty());
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir =
            std::env::temp_dir().join(format!("pv-registry-test-{}", random_hex::<8>().unwrap()));
        std::fs::create_dir_all(&dir).unwrap();
        let registry = VaultRegistry::open(dir.join("vaults.json"));
        let entries = vec![RegistryEntry {
            vault_id: "aabb".to_owned(),
            name: "Personal".to_owned(),
            path: r"D:\Vaults\Personal.pvmvault".to_owned(),
            created_at: 1,
            last_used_at: 2,
        }];
        registry.save(&entries).unwrap();
        assert_eq!(registry.load(), entries);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn corrupt_file_loads_empty() {
        let dir =
            std::env::temp_dir().join(format!("pv-registry-test-{}", random_hex::<8>().unwrap()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vaults.json");
        std::fs::write(&path, b"not-json{").unwrap();
        let registry = VaultRegistry::open(path);
        assert!(registry.load().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn upsert_deduplicates_by_path() {
        let mut entries = Vec::new();
        let a = RegistryEntry {
            vault_id: "1".to_owned(),
            name: "A".to_owned(),
            path: "/a".to_owned(),
            created_at: 1,
            last_used_at: 1,
        };
        let mut b = a.clone();
        b.name = "B".to_owned();
        b.last_used_at = 2;
        VaultRegistry::upsert(&mut entries, a);
        VaultRegistry::upsert(&mut entries, b);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "B");
        assert_eq!(entries[0].last_used_at, 2);
    }
}
