#![allow(clippy::unwrap_used)]

use std::io;

use vault_security::VaultError;

#[test]
fn disk_full_and_quota_errors_map_to_resource_exhausted() {
    for code in [39, 112, 1816] {
        let error = VaultError::from(io::Error::from_raw_os_error(code));
        assert_eq!(error.category(), "resource_exhausted");
    }
    let error = VaultError::from(io::Error::from(io::ErrorKind::PermissionDenied));
    assert_eq!(error.category(), "io_error");
}

#[test]
fn manager_codes_are_stable_and_do_not_change_v1() {
    assert_eq!(VaultError::PasswordOrIntegrityFailure.code(), 1_000);
    assert_eq!(VaultError::ManagerLocked.code(), 8_001);
    assert_eq!(VaultError::ManagerLocked.category(), "locked");
    assert_eq!(
        VaultError::ManagerWrongPassword.category(),
        "wrong_password"
    );
    assert_eq!(VaultError::ManagerSessionExpired.code(), 8_008);
    assert_eq!(VaultError::ManagerTargetExists.code(), 8_009);
    assert_eq!(VaultError::ManagerLockConflict.category(), "busy");
}

#[test]
fn cancellation_token_commit_is_serialized_with_cancel() {
    let token = vault_security::CancellationToken::default();
    let ran = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let marker = ran.clone();
    token
        .commit(|| {
            marker.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok::<(), VaultError>(())
        })
        .unwrap();
    assert!(ran.load(std::sync::atomic::Ordering::SeqCst));
    token.cancel();
    assert!(matches!(
        token.commit(|| Ok::<(), VaultError>(())),
        Err(VaultError::Cancelled)
    ));
}
