use cc_core::{CcError, CcResult};
use keyring::{Entry, Error as KeyringError};

const SERVICE: &str = "com.codecauldron.app";

#[derive(Default)]
pub struct SecretVault;

impl SecretVault {
    pub fn set(&self, account: &str, secret: &str) -> CcResult<()> {
        if account.trim().is_empty() || secret.is_empty() {
            return Err(CcError::validation("凭据账号和密钥不能为空"));
        }
        let entry = Entry::new(SERVICE, account)
            .map_err(|error| CcError::new("KEYRING_UNAVAILABLE", format!("系统凭据库不可用: {error}")))?;
        entry
            .set_password(secret)
            .map_err(|error| CcError::new("KEYRING_WRITE_FAILED", format!("无法写入系统凭据库: {error}")))
    }

    pub fn get(&self, account: &str) -> CcResult<Option<String>> {
        let entry = Entry::new(SERVICE, account)
            .map_err(|error| CcError::new("KEYRING_UNAVAILABLE", format!("系统凭据库不可用: {error}")))?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(CcError::new(
                "KEYRING_READ_FAILED",
                format!("无法读取系统凭据库: {error}"),
            )),
        }
    }

    pub fn has(&self, account: &str) -> bool {
        self.get(account).ok().flatten().is_some()
    }

    pub fn delete(&self, account: &str) -> CcResult<()> {
        let entry = Entry::new(SERVICE, account)
            .map_err(|error| CcError::new("KEYRING_UNAVAILABLE", format!("系统凭据库不可用: {error}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(CcError::new(
                "KEYRING_DELETE_FAILED",
                format!("无法删除系统凭据: {error}"),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cc_core::ProviderConfig;
    use cc_core::store::Database;

    #[test]
    fn system_keyring_round_trips_and_deletes_a_temporary_secret() {
        let account = format!("codecauldron-test-{}", uuid::Uuid::new_v4());
        let secret = ["fixture", "credential", "roundtrip"].concat();
        let vault = SecretVault::default();

        vault.set(&account, &secret).expect("store test secret");
        let loaded = vault.get(&account).expect("load test secret");
        let existed = vault.has(&account);
        vault.delete(&account).expect("delete test secret");
        let after_delete = vault.get(&account).expect("verify test secret deletion");

        assert_eq!(loaded.as_deref(), Some(secret.as_str()));
        assert!(existed);
        assert_eq!(after_delete, None);
    }

    #[test]
    fn secret_is_absent_from_provider_serialization_and_database_bytes() {
        let account = format!("codecauldron-test-{}", uuid::Uuid::new_v4());
        let secret = ["fixture", "credential", "disk-check"].concat();
        let directory = tempfile::tempdir().expect("temp directory");
        let database_path = directory.path().join("codecauldron.db");
        let provider = ProviderConfig {
            id: "test-provider".into(),
            kind: "openai_compatible".into(),
            preset: Some("custom".into()),
            display_name: "test".into(),
            base_url: "https://api.example.test/v1".into(),
            model_name: "test-model".into(),
            keyring_account: Some(account.clone()),
            enabled: true,
            priority: 1,
            timeout_ms: 30_000,
            max_retries: 1,
            input_cost_per_million: None,
            output_cost_per_million: None,
            currency: None,
            created_at: String::new(),
            has_key: true,
        };
        let vault = SecretVault::default();
        vault.set(&account, &secret).expect("store test secret");

        {
            let database = Database::open(&database_path).expect("open database");
            database.save_provider(&provider).expect("save provider");
        }

        let serialized = serde_json::to_string(&provider).expect("serialize provider");
        assert!(!serialized.contains(&secret));

        let loaded = vault.get(&account).expect("load test secret");
        let database_bytes = std::fs::read(&database_path).expect("read database bytes");
        let leaked_in_database = database_bytes
            .windows(secret.len())
            .any(|window| window == secret.as_bytes());
        let leaked_in_directory = std::fs::read_dir(directory.path())
            .expect("read test directory")
            .filter_map(Result::ok)
            .filter_map(|entry| std::fs::read(entry.path()).ok())
            .any(|bytes| bytes.windows(secret.len()).any(|window| window == secret.as_bytes()));
        vault.delete(&account).expect("delete test secret");

        assert_eq!(loaded.as_deref(), Some(secret.as_str()));
        assert!(!leaked_in_database);
        assert!(!leaked_in_directory);
    }
}

