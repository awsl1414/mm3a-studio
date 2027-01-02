use std::collections::HashMap;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use super::*;

fn sample_creds(region: CommunityRegion, suffix: &str) -> StoredRegionCredentials {
    StoredRegionCredentials {
        region,
        account_hint: Some("us***@example.invalid".to_owned()),
        nickname: None,
        user_uuid: None,
        email: None,
        avatar_path: None,
        tokens: AccountSessionTokens {
            access_token: format!("acc_secret_{suffix}"),
            refresh_token: format!("ref_secret_{suffix}"),
            expires_at_unix_sec: 1_900_000_000,
        },
        saved_at_unix_sec: 1_800_000_000,
    }
}

fn temp_test_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "mm3a-cred-test-{label}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[derive(Default)]
struct MockKeyringBackend {
    available: bool,
    corrupt: bool,
    data: Mutex<HashMap<(String, String), String>>,
}

impl KeyringBackend for MockKeyringBackend {
    fn name(&self) -> &'static str {
        "mock-keyring"
    }

    fn is_available(&self) -> bool {
        self.available
    }

    fn get_secret(&self, service: &str, account: &str) -> Result<Option<String>, CommunityError> {
        if self.corrupt {
            return Ok(Some("{corrupt".to_owned()));
        }
        let guard = self.data.lock().expect("mock lock");
        Ok(guard
            .get(&(service.to_owned(), account.to_owned()))
            .cloned())
    }

    fn set_secret(&self, service: &str, account: &str, secret: &str) -> Result<(), CommunityError> {
        let mut guard = self.data.lock().expect("mock lock");
        guard.insert((service.to_owned(), account.to_owned()), secret.to_owned());
        Ok(())
    }

    fn delete_secret(&self, service: &str, account: &str) -> Result<(), CommunityError> {
        let mut guard = self.data.lock().expect("mock lock");
        guard.remove(&(service.to_owned(), account.to_owned()));
        Ok(())
    }
}

#[test]
fn redacts_tokens_in_all_credential_debug_outputs() {
    let creds = sample_creds(CommunityRegion::Cn, "top_secret_987");
    let dbg = format!("{creds:?}");
    assert!(!dbg.contains("acc_secret_top_secret_987"));
    assert!(!dbg.contains("ref_secret_top_secret_987"));
    assert!(dbg.contains("[REDACTED]"));

    let mem = InMemoryCredentialStore::new();
    mem.save(&creds).expect("内存写入应成功");
    let mem_dbg = format!("{mem:?}");
    assert!(!mem_dbg.contains("acc_secret_top_secret_987"));
    assert!(!mem_dbg.contains("ref_secret_top_secret_987"));
    assert!(mem_dbg.contains("Cn"));

    assert_eq!(mask_account_hint("alice@example.com"), "al***@example.com");
    assert_eq!(mask_account_hint("13800138000"), "138****8000");
    assert_eq!(mask_account_hint("ab"), "a***");
}

#[cfg(unix)]
#[test]
fn isolated_file_store_enforces_0600_0700_multi_region_and_atomic_cleanup() {
    let dir = temp_test_dir("isolated");
    let store = IsolatedFileCredentialStore::new(&dir);

    assert_eq!(store.load(CommunityRegion::Cn).expect("空读"), None);
    assert_eq!(store.list_regions().expect("空列举"), Vec::new());

    let cn = sample_creds(CommunityRegion::Cn, "cn1");
    let jp = sample_creds(CommunityRegion::Jp, "jp1");
    store.save(&cn).expect("保存 CN");
    store.save(&jp).expect("保存 JP");

    let dir_mode = fs::metadata(&dir).expect("dir meta").permissions().mode() & 0o777;
    let file_mode = fs::metadata(store.file_path())
        .expect("file meta")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(dir_mode, 0o700, "凭据目录权限必须精确等于 0700");
    assert_eq!(file_mode, 0o600, "凭据文件权限必须精确等于 0600");

    assert_eq!(store.load(CommunityRegion::Cn).expect("读 CN"), Some(cn));
    assert_eq!(store.load(CommunityRegion::Jp).expect("读 JP"), Some(jp));
    assert_eq!(
        store.load(CommunityRegion::Global).expect("读 Global"),
        None
    );
    assert_eq!(
        store.list_regions().expect("列举"),
        vec![CommunityRegion::Cn, CommunityRegion::Jp]
    );

    // 确认无残留临时文件。
    let entries: Vec<_> = fs::read_dir(&dir)
        .expect("读目录")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec![CREDENTIALS_FILE_NAME.to_owned()]);

    store.delete(CommunityRegion::Cn).expect("删除 CN");
    assert_eq!(
        store.list_regions().expect("列举剩余"),
        vec![CommunityRegion::Jp]
    );
    store.delete(CommunityRegion::Jp).expect("删除 JP");
    assert!(!store.file_path().exists(), "删空最后区域后应清理凭据文件");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn isolated_file_store_reports_corrupt_and_invalid_files_explicitly() {
    let dir = temp_test_dir("corrupt");
    fs::create_dir_all(&dir).expect("创建目录");
    let store = IsolatedFileCredentialStore::new(&dir);

    // 损坏 JSON
    fs::write(store.file_path(), b"{not json").expect("写入损坏文件");
    let err = store.load(CommunityRegion::Cn);
    assert!(matches!(
        err,
        Err(CommunityError::CredentialStore {
            operation: "decode_file",
            ..
        })
    ));

    // 错误 schema_version
    fs::write(store.file_path(), br#"{"schemaVersion":99,"regions":{}}"#)
        .expect("写入版本错误文件");
    assert!(matches!(
        store.load(CommunityRegion::Cn),
        Err(CommunityError::CredentialStore {
            operation: "validate_file",
            ..
        })
    ));

    // 区域键与内部字段不一致
    fs::write(
        store.file_path(),
        br#"{"schemaVersion":1,"regions":{"cn":{"region":"jp","tokens":{"accessToken":"a","refreshToken":"r","expiresAtUnixSec":1},"savedAtUnixSec":1}}}"#,
    )
    .expect("写入区域不匹配文件");
    assert!(matches!(
        store.load(CommunityRegion::Cn),
        Err(CommunityError::CredentialStore {
            operation: "validate",
            ..
        })
    ));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn layered_store_falls_back_when_keyring_unavailable_and_purges_both_on_delete() {
    let dir = temp_test_dir("layered");
    let fallback_file = IsolatedFileCredentialStore::new(&dir);
    let unavailable = Arc::new(UnavailableKeyringBackend);
    let layered_headless = LayeredCredentialStore::with_keyring_and_file(
        SystemKeyringBridge::new(unavailable),
        IsolatedFileCredentialStore::new(&dir),
    );

    let cn = sample_creds(CommunityRegion::Cn, "headless");
    layered_headless.save(&cn).expect("无 Keyring 应安全回退");
    assert!(fallback_file.file_path().exists());
    assert_eq!(
        layered_headless.load(CommunityRegion::Cn).expect("读取"),
        Some(cn.clone())
    );

    // Keyring 恢复可用后保存，应写入 Keyring 并清除回退文件旧副本。
    let backend = Arc::new(MockKeyringBackend {
        available: true,
        corrupt: false,
        data: Mutex::new(HashMap::new()),
    });
    let layered_active = LayeredCredentialStore::with_keyring_and_file(
        SystemKeyringBridge::new(backend),
        IsolatedFileCredentialStore::new(&dir),
    );
    let updated = sample_creds(CommunityRegion::Cn, "keyring_new");
    layered_active.save(&updated).expect("应写入主后端");
    assert!(
        !fallback_file.file_path().exists(),
        "旧回退文件副本应被清理"
    );
    assert_eq!(
        layered_active
            .load(CommunityRegion::Cn)
            .expect("从主后端读"),
        Some(updated)
    );
    assert_eq!(
        layered_active.list_regions().expect("列举"),
        vec![CommunityRegion::Cn]
    );
    layered_active.delete(CommunityRegion::Cn).expect("删除");
    assert_eq!(
        layered_active.load(CommunityRegion::Cn).expect("已清空"),
        None
    );

    // 主后端数据损坏必须 fail-closed 报错，绝不能静默回退掩盖错误。
    let corrupt_backend = Arc::new(MockKeyringBackend {
        available: true,
        corrupt: true,
        data: Mutex::new(HashMap::new()),
    });
    let layered_corrupt = LayeredCredentialStore::with_keyring_and_file(
        SystemKeyringBridge::new(corrupt_backend),
        IsolatedFileCredentialStore::new(&dir),
    );
    assert!(matches!(
        layered_corrupt.load(CommunityRegion::Cn),
        Err(CommunityError::CredentialStore {
            operation: "decode_keyring",
            ..
        })
    ));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn isolated_file_store_save_recovers_from_corrupt_file_while_load_stays_fail_closed() {
    let dir = temp_test_dir("save-recover");
    fs::create_dir_all(&dir).expect("创建目录");
    let store = IsolatedFileCredentialStore::new(&dir);

    // 1. 损坏 JSON：load 必须 fail-closed，但 save 应自动重置并原子覆盖成功，允许用户重新登录。
    fs::write(store.file_path(), b"{broken-json").expect("写入损坏文件");
    assert!(matches!(
        store.load(CommunityRegion::Cn),
        Err(CommunityError::CredentialStore {
            operation: "decode_file",
            ..
        })
    ));

    let cn = sample_creds(CommunityRegion::Cn, "relogin");
    store
        .save(&cn)
        .expect("遇到损坏文件时 save 应覆盖恢复而非永久阻断登录");
    assert_eq!(
        store.load(CommunityRegion::Cn).expect("恢复后可读"),
        Some(cn)
    );

    // 2. 非法 schemaVersion：load 必须 fail-closed，save 同样可恢复覆盖。
    fs::write(store.file_path(), br#"{"schemaVersion":99,"regions":{}}"#)
        .expect("写入非法版本文件");
    assert!(matches!(
        store.load(CommunityRegion::Jp),
        Err(CommunityError::CredentialStore {
            operation: "validate_file",
            ..
        })
    ));
    let jp = sample_creds(CommunityRegion::Jp, "relogin-jp");
    store
        .save(&jp)
        .expect("遇到非法版本号时 save 应原子覆盖恢复");
    assert_eq!(
        store.load(CommunityRegion::Jp).expect("恢复后可读 JP"),
        Some(jp)
    );

    let _ = fs::remove_dir_all(&dir);
}
