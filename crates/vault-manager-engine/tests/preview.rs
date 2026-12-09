#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use image::{ExtendedColorType, ImageEncoder};
use vault_manager_engine::{Asset, AssetQuery, ImportOptions, ManagerService, TextEncoding};
use vault_security::{CancellationToken, VaultError};

const PASSWORD: &str = "correct horse battery staple";

fn import_bytes(service: &ManagerService, directory: &Path, name: &str, bytes: &[u8]) -> Asset {
    let source = directory.join(name);
    fs::write(&source, bytes).unwrap();
    service
        .import_files(
            std::slice::from_ref(&source),
            [0; 16],
            ImportOptions::default(),
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    service
        .list_assets(&AssetQuery {
            text: name.to_owned(),
            limit: 10,
            ..AssetQuery::default()
        })
        .unwrap()
        .assets
        .into_iter()
        .find(|asset| asset.name.as_str() == name)
        .unwrap()
}

fn png(width: u32, height: u32, red: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    let pixels = vec![red; width as usize * height as usize * 4];
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&pixels, width, height, ExtendedColorType::Rgba8)
        .unwrap();
    bytes
}

fn hex_id(bytes: [u8; 16]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn text_preview_progress_close_and_lock_invalidation() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let mut utf16 = vec![0xff, 0xfe];
    for unit in "hello 世界".encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Preview", PASSWORD)
        .unwrap();
    let utf16_asset = import_bytes(&service, temp.path(), "utf16.txt", &utf16);
    let gb_asset = import_bytes(&service, temp.path(), "gb.txt", &[0xd6, 0xd0, 0xce, 0xc4]);

    let utf16_ticket = service.open_asset_reader(&utf16_asset.asset_id).unwrap();
    let preview = service
        .read_text_preview(&utf16_ticket.token, None)
        .unwrap();
    assert_eq!(preview.encoding, TextEncoding::Utf16Le);
    assert_eq!(&*preview.text, "hello 世界");
    assert!(!preview.truncated);

    let gb_ticket = service.open_asset_reader(&gb_asset.asset_id).unwrap();
    let preview = service
        .read_text_preview(&gb_ticket.token, Some(TextEncoding::Gb18030))
        .unwrap();
    assert_eq!(&*preview.text, "中文");

    let progress = r#"{"v":1,"offset":42}"#;
    service
        .save_reading_progress(&utf16_asset.asset_id, progress)
        .unwrap();
    assert_eq!(
        service
            .get_asset_detail(&utf16_asset.asset_id)
            .unwrap()
            .progress
            .as_str(),
        progress
    );
    assert!(matches!(
        service.save_reading_progress(&utf16_asset.asset_id, &"x".repeat(4_097)),
        Err(VaultError::ManagerLimit)
    ));

    service.close_asset_reader(&gb_ticket.token).unwrap();
    assert!(matches!(
        service.read_text_preview(&gb_ticket.token, None),
        Err(VaultError::ManagerSessionExpired)
    ));

    let path = service.get_vault_status().path.unwrap();
    service.lock_vault().unwrap();
    assert!(matches!(
        service.read_text_preview(&utf16_ticket.token, None),
        Err(VaultError::ManagerLocked)
    ));
    service.open_vault(&path, PASSWORD).unwrap();
    assert_eq!(
        service
            .get_asset_detail(&utf16_asset.asset_id)
            .unwrap()
            .progress
            .as_str(),
        progress
    );
}

#[test]
fn video_thumbnail_from_native_engine_is_validated_and_encrypted() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Videos", PASSWORD)
        .unwrap();
    let video = import_bytes(&service, temp.path(), "clip.mp4", b"synthetic video");
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85)
        .encode(
            vec![0x40; 640 * 360 * 3].as_slice(),
            640,
            360,
            ExtendedColorType::Rgb8,
        )
        .unwrap();
    let generated = service
        .store_thumbnail_jpeg(&video.asset_id, &jpeg)
        .unwrap();
    let thumbnail = service.get_asset_thumbnail(&video.asset_id).unwrap();
    assert_eq!(thumbnail.mime, "image/jpeg");
    assert!(
        service
            .store_thumbnail_jpeg(&video.asset_id, b"bad jpeg")
            .is_err()
    );
    assert_eq!(
        service.get_asset_detail(&video.asset_id).unwrap().thumb_id,
        generated.thumb_id
    );
}

#[test]
fn quiet_reader_reads_do_not_reset_auto_lock_clock() {
    // ADR-0028 第 10 条：查看器窗口的票据为 quiet——媒体读取属后台行为，不得重置自动锁定时钟。
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Quiet", PASSWORD)
        .unwrap();
    let bytes = png(64, 64, 0x20);
    let asset = import_bytes(&service, temp.path(), "quiet.png", &bytes);
    service.update_vault_settings(5, 0, 0).unwrap();

    let idle_ticket = service.open_asset_reader_quiet(&asset.asset_id).unwrap();
    service.record_activity_at(1_000);
    // 读取成功，但 quiet 票据不推进 last_activity：5 分钟一到仍应判定自动锁定。
    let _ = service
        .read_asset_reader_range(&idle_ticket.token, 0, 8)
        .unwrap();
    assert!(service.should_auto_lock(1_300));

    // 对照：普通（非 quiet）票据的读取会重置时钟。
    let live_ticket = service.open_asset_reader(&asset.asset_id).unwrap();
    service.record_activity_at(1_000);
    let _ = service
        .read_asset_reader_range(&live_ticket.token, 0, 8)
        .unwrap();
    assert!(!service.should_auto_lock(1_300));
}

#[test]
fn image_preview_thumbnail_regeneration_and_batch_commit() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Images", PASSWORD)
        .unwrap();
    let first_bytes = png(640, 480, 0x40);
    let first = import_bytes(&service, temp.path(), "first.png", &first_bytes);
    let second = import_bytes(&service, temp.path(), "second.png", &png(800, 400, 0x80));
    let invalid = import_bytes(&service, temp.path(), "invalid.png", b"not an image");

    let ticket = service.open_asset_reader(&first.asset_id).unwrap();
    assert_eq!(
        &*service
            .read_asset_reader_range(&ticket.token, 0, 8)
            .unwrap(),
        &first_bytes[..8]
    );
    service.close_asset_reader(&ticket.token).unwrap();
    assert!(matches!(
        service.read_asset_reader_range(&ticket.token, 0, 1),
        Err(VaultError::ManagerSessionExpired)
    ));

    let generated = service.generate_thumbnail(&first.asset_id).unwrap();
    assert!(!generated.replaced);
    assert_eq!((generated.width, generated.height), (320, 240));
    let thumbnail = service.get_asset_thumbnail(&first.asset_id).unwrap();
    assert_eq!((thumbnail.width, thumbnail.height), (320, 240));
    assert_eq!(thumbnail.mime, "image/jpeg");
    assert!(!thumbnail.jpeg.is_empty());

    let vault_path = service.get_vault_status().path.unwrap();
    let old_path = vault_path
        .join("thumbs")
        .join(format!("{}.pvt", hex_id(generated.thumb_id)));
    fs::write(&old_path, b"broken thumbnail").unwrap();
    assert!(service.get_asset_thumbnail(&first.asset_id).is_err());
    let regenerated = service.generate_thumbnail(&first.asset_id).unwrap();
    assert!(regenerated.replaced);
    assert_ne!(regenerated.thumb_id, generated.thumb_id);
    assert!(!old_path.exists());
    assert!(service.get_asset_thumbnail(&first.asset_id).is_ok());

    let generation = service.get_vault_info().unwrap().manifest_generation;
    let report = service
        .generate_thumbnails(&[second.asset_id, invalid.asset_id, second.asset_id])
        .unwrap();
    assert_eq!(report.generated, 1);
    assert_eq!(report.failed, vec![invalid.asset_id]);
    assert_eq!(
        service.get_vault_info().unwrap().manifest_generation,
        generation + 1
    );
    assert_eq!(
        service
            .get_asset_detail(&invalid.asset_id)
            .unwrap()
            .thumb_id,
        [0; 16]
    );
    assert!(service.generate_thumbnail(&invalid.asset_id).is_err());
    assert_eq!(fs::read_dir(vault_path.join(".tmp")).unwrap().count(), 0);
}
