#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::fs;

use vault_manager_engine::{AssetQuery, ImportOptions, ManagerService};
use vault_manager_media::protocol::MEDIA_HOST;
use vault_security::{CancellationToken, VaultError};

const PASSWORD: &str = "correct horse battery staple";

fn hex_id(bytes: [u8; 16]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn preview_token_is_bound_to_one_asset_and_invalidated_by_lock() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let first_path = temp.path().join("first.txt");
    let second_path = temp.path().join("second.txt");
    fs::write(&first_path, b"first").unwrap();
    fs::write(&second_path, b"second").unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Tokens", PASSWORD)
        .unwrap();
    service
        .import_files(
            &[first_path, second_path],
            [0; 16],
            ImportOptions::default(),
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    let assets = service
        .list_assets(&AssetQuery {
            limit: 10,
            ..AssetQuery::default()
        })
        .unwrap()
        .assets;
    let first = assets
        .iter()
        .find(|asset| asset.name.as_str() == "first.txt")
        .unwrap();
    let second = assets
        .iter()
        .find(|asset| asset.name.as_str() == "second.txt")
        .unwrap();

    let ticket = service.open_asset_reader(&first.asset_id).unwrap();
    assert_eq!(ticket.token.len(), 64);
    assert_eq!(
        ticket.stream_url,
        format!(
            "http://{MEDIA_HOST}/s/{}/asset/{}/stream",
            ticket.token,
            hex_id(first.asset_id)
        )
    );
    assert!(ticket.thumb_url.is_none());
    service
        .validate_asset_reader(&ticket.token, first.asset_id)
        .unwrap();
    assert!(matches!(
        service.validate_asset_reader(&ticket.token, second.asset_id),
        Err(VaultError::ManagerSessionExpired)
    ));
    assert!(matches!(
        service.read_asset_reader_range_for_asset(&ticket.token, second.asset_id, 0, 1),
        Err(VaultError::ManagerSessionExpired)
    ));
    assert_eq!(
        &*service
            .read_asset_reader_range_for_asset(&ticket.token, first.asset_id, 0, 5)
            .unwrap(),
        b"first"
    );

    service.lock_vault().unwrap();
    assert!(matches!(
        service.validate_asset_reader(&ticket.token, first.asset_id),
        Err(VaultError::ManagerLocked)
    ));
}
