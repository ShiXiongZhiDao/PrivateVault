#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::fs;

use sha2::{Digest, Sha256};
use vault_manager_engine::{AssetQuery, ImportOptions, ManagerService};
use vault_security::CancellationToken;

const PASSWORD: &str = "correct horse battery staple";

fn write_file(path: &std::path::Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

#[test]
fn asset_folder_tag_trash_workflow() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let source = temp.path().join("source.txt");
    write_file(&source, b"original bytes");
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Workflow", PASSWORD)
        .unwrap();

    let folder_id = service.create_folder([0; 16], "Docs").unwrap();
    let tag_id = service.create_tag("important").unwrap();
    let mut progress = Vec::new();
    let report = service
        .import_files(
            std::slice::from_ref(&source),
            folder_id,
            ImportOptions::default(),
            &mut |value| progress.push(value),
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(report.imported, 1);
    assert!(!progress.is_empty());
    assert_eq!(fs::read(&source).unwrap(), b"original bytes");

    let page = service
        .list_assets(&AssetQuery {
            limit: 100,
            ..AssetQuery::default()
        })
        .unwrap();
    assert_eq!(page.total, 1);
    let asset_id = page.assets[0].asset_id;
    service.rename_asset(&asset_id, "renamed.txt").unwrap();
    service.set_favorite(&asset_id, true).unwrap();
    service.assign_tags(&[asset_id], &[tag_id]).unwrap();
    let tagged = service
        .list_assets(&AssetQuery {
            text: "important".to_owned(),
            limit: 10,
            ..AssetQuery::default()
        })
        .unwrap();
    assert_eq!(tagged.total, 1);
    service.move_assets(&[asset_id], [0; 16]).unwrap();
    service.remove_tags(&[asset_id], &[tag_id]).unwrap();
    service.delete_tag(tag_id).unwrap();

    let group = service.soft_delete_assets(&[asset_id]).unwrap();
    let trash = service
        .list_assets(&AssetQuery {
            trash: true,
            limit: 10,
            ..AssetQuery::default()
        })
        .unwrap();
    assert_eq!(trash.total, 1);
    service.restore_trash(&[group]).unwrap();
    assert_eq!(
        service
            .list_assets(&AssetQuery {
                limit: 10,
                ..AssetQuery::default()
            })
            .unwrap()
            .total,
        1
    );
    let group = service.soft_delete_assets(&[asset_id]).unwrap();
    let purged = service.purge_trash(&[group]).unwrap();
    assert_eq!(purged.assets, 1);
    assert_eq!(purged.objects_deleted, 1);
    assert!(service.scan_orphans().unwrap().objects.is_empty());

    let nested = service.create_folder(folder_id, "Nested").unwrap();
    service.delete_folder(nested).unwrap();
    let folders = service.list_folders().unwrap();
    assert!(
        folders
            .iter()
            .any(|folder| folder.id == nested && folder.deleted)
    );
}

#[test]
fn folder_import_preserves_tree_and_skips_junk() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let source = temp.path().join("source-tree");
    write_file(&source.join("root.txt"), b"root");
    write_file(&source.join(".hidden"), b"hidden");
    write_file(&source.join("desktop.ini"), b"junk");
    write_file(&source.join("sub/child.txt"), b"child");
    let junction = source.join("junction");
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&junction)
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success());

    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "FolderImport", PASSWORD)
        .unwrap();
    let destination = service.create_folder([0; 16], "Import").unwrap();
    let report = service
        .import_files(
            std::slice::from_ref(&source),
            destination,
            ImportOptions::default(),
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(report.imported, 3);
    assert!(
        report
            .skipped
            .iter()
            .any(|item| item.path.ends_with("desktop.ini"))
    );
    assert!(
        report
            .skipped
            .iter()
            .any(|item| item.path.ends_with("junction"))
    );
    let folders = service.list_folders().unwrap();
    assert!(folders.iter().any(|folder| folder.name.as_str() == "sub"));
    assert_eq!(fs::read(source.join("root.txt")).unwrap(), b"root");
}

#[test]
fn preflight_reports_existing_and_selected_duplicates() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let original = temp.path().join("original.bin");
    write_file(&original, b"duplicate");
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Preflight", PASSWORD)
        .unwrap();
    service
        .import_files(
            std::slice::from_ref(&original),
            [0; 16],
            ImportOptions::default(),
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    let asset_id = service
        .list_assets(&AssetQuery {
            limit: 10,
            ..AssetQuery::default()
        })
        .unwrap()
        .assets[0]
        .asset_id;
    let batch = temp.path().join("batch");
    let first = batch.join("a.bin");
    let second = batch.join("b.bin");
    write_file(&first, b"duplicate");
    write_file(&second, b"duplicate");
    write_file(&batch.join("unique.bin"), b"different");
    write_file(&batch.join("desktop.ini"), b"junk");

    let preflight = service.preflight_import(&[batch]).unwrap();

    assert_eq!(preflight.files_total, 3);
    assert_eq!(preflight.bytes_total, 27);
    assert_eq!(preflight.duplicate_groups.len(), 1);
    let group = &preflight.duplicate_groups[0];
    assert_eq!(group.hash, hex(&Sha256::digest(b"duplicate")));
    assert_eq!(group.name, "a.bin");
    assert_eq!(group.size, 9);
    assert_eq!(group.paths, vec![first, second]);
    assert_eq!(group.existing_asset_ids, vec![asset_id]);
}

#[test]
fn skip_duplicates_skips_existing_content_but_default_imports_it() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let original = temp.path().join("original.bin");
    let copy = temp.path().join("copy.bin");
    write_file(&original, b"same content");
    write_file(&copy, b"same content");
    let service = ManagerService::new();
    service.create_vault(temp.path(), "Skip", PASSWORD).unwrap();
    service
        .import_files(
            std::slice::from_ref(&original),
            [0; 16],
            ImportOptions::default(),
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();

    let skipped = service
        .import_files(
            std::slice::from_ref(&copy),
            [0; 16],
            ImportOptions {
                skip_duplicates: true,
                ..ImportOptions::default()
            },
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(skipped.imported, 0);
    assert_eq!(skipped.skipped.len(), 1);
    assert_eq!(skipped.skipped[0].reason, "duplicate");
    assert_eq!(service.get_vault_info().unwrap().asset_count, 1);

    let imported = service
        .import_files(
            std::slice::from_ref(&copy),
            [0; 16],
            ImportOptions::default(),
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(imported.imported, 1);
    assert!(imported.skipped.is_empty());
    assert_eq!(service.get_vault_info().unwrap().asset_count, 2);
}

#[test]
fn skip_duplicates_deduplicates_within_batch_with_stable_progress_totals() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let first = temp.path().join("first.bin");
    let second = temp.path().join("second.bin");
    write_file(&first, b"batch same");
    write_file(&second, b"batch same");
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "BatchDedup", PASSWORD)
        .unwrap();
    let mut progress = Vec::new();

    let report = service
        .import_files(
            &[first, second],
            [0; 16],
            ImportOptions {
                skip_duplicates: true,
                ..ImportOptions::default()
            },
            &mut |value| progress.push(value),
            &CancellationToken::default(),
        )
        .unwrap();

    assert_eq!(report.imported, 1);
    assert_eq!(report.skipped.len(), 1);
    assert_eq!(report.skipped[0].reason, "duplicate");
    assert_eq!(service.get_vault_info().unwrap().asset_count, 1);
    assert_eq!(progress[0].files_total, 2);
    assert_eq!(progress[0].bytes_total, 20);
    assert!(
        progress
            .iter()
            .all(|value| value.files_total == 2 && value.bytes_total == 20)
    );
    assert_eq!(progress.last().unwrap().files_done, 2);
}

#[test]
fn direct_system_junk_is_skipped_with_zero_totals() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let junk = temp.path().join("desktop.ini");
    let valid = temp.path().join("valid.txt");
    write_file(&junk, b"junk");
    write_file(&valid, b"valid");
    let service = ManagerService::new();
    service.create_vault(temp.path(), "Junk", PASSWORD).unwrap();
    let mut progress = Vec::new();
    let report = service
        .import_files(
            &[junk, valid],
            [0; 16],
            ImportOptions::default(),
            &mut |value| progress.push(value),
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(report.imported, 1);
    assert_eq!(report.skipped.len(), 1);
    assert!(
        progress
            .iter()
            .all(|value| value.files_total == 1 && value.files_done <= 1)
    );
    assert_eq!(progress.last().unwrap().files_done, 1);
    assert_eq!(service.get_vault_info().unwrap().asset_count, 1);
}

#[test]
fn failed_import_and_cancel_do_not_commit_assets() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Failures", PASSWORD)
        .unwrap();
    let report = service
        .import_files(
            &[temp.path().join("missing.bin")],
            [0; 16],
            ImportOptions::default(),
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(report.imported, 0);
    assert_eq!(report.skipped.len(), 1);

    let source = temp.path().join("source.bin");
    write_file(&source, b"data");
    let cancel = CancellationToken::default();
    cancel.cancel();
    let report = service
        .import_files(
            &[source],
            [0; 16],
            ImportOptions::default(),
            &mut |_| {},
            &cancel,
        )
        .unwrap();
    assert!(report.cancelled);
    assert_eq!(report.imported, 0);
    assert!(service.scan_orphans().unwrap().objects.is_empty());
}

#[test]
fn thousand_file_batch_commits_once() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let source = temp.path().join("many");
    for index in 0..1000 {
        write_file(&source.join(format!("file-{index:04}.txt")), b"x");
    }
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Batch", PASSWORD)
        .unwrap();
    let report = service
        .import_files(
            &[source],
            [0; 16],
            ImportOptions::default(),
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(report.imported, 1000);
    assert_eq!(service.get_vault_info().unwrap().asset_count, 1000);
    assert_eq!(service.get_vault_info().unwrap().manifest_generation, 2);
}

#[test]
fn plaintext_export_never_overwrites() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let source = temp.path().join("plain.txt");
    write_file(&source, b"plaintext bytes");
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Plain", PASSWORD)
        .unwrap();
    service
        .import_files(
            &[source],
            [0; 16],
            ImportOptions::default(),
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    let asset = service
        .list_assets(&AssetQuery {
            limit: 10,
            ..AssetQuery::default()
        })
        .unwrap()
        .assets[0]
        .clone();
    let destination = temp.path().join("export");
    fs::create_dir_all(&destination).unwrap();
    let journal = vault_io::CleanupJournal::open(temp.path().join("cleanup.journal")).unwrap();
    let report = service
        .export_assets_plain(
            &[asset.asset_id],
            &destination,
            &journal,
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(report.exported, 1);
    assert_eq!(
        fs::read(destination.join("plain.txt")).unwrap(),
        b"plaintext bytes"
    );
    let report = service
        .export_assets_plain(
            &[asset.asset_id],
            &destination,
            &journal,
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(report.exported, 0);
    assert_eq!(report.skipped.len(), 1);
}

#[test]
fn batch_pvlt_import_keeps_partial_success_when_one_container_fails() {
    use secrecy::SecretString;

    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let journal = vault_io::CleanupJournal::open(temp.path().join("cleanup.journal")).unwrap();
    let pvlt_dir = temp.path().join("pvlt");
    fs::create_dir_all(&pvlt_dir).unwrap();
    let source_bytes: Vec<u8> = (0..1024).map(|index| (index % 251) as u8).collect();
    let mut containers = Vec::new();
    for name in ["batch-a.bin", "batch-b.bin"] {
        containers.push(
            vault_engine::encrypt_stream(
                std::io::Cursor::new(&source_bytes),
                name,
                source_bytes.len() as u64,
                &pvlt_dir,
                SecretString::from(PASSWORD),
                &journal,
                "create-pvlt",
                |_| {},
                &CancellationToken::default(),
            )
            .unwrap(),
        );
    }
    // 第三个容器用不同密码加密，确认批量导入把它记为跳过而不影响前两个。
    let wrong = vault_engine::encrypt_stream(
        std::io::Cursor::new(&source_bytes),
        "batch-c.bin",
        source_bytes.len() as u64,
        &pvlt_dir,
        SecretString::from("another password"),
        &journal,
        "create-pvlt",
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    containers.push(wrong);

    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Batch", PASSWORD)
        .unwrap();
    // 预检不能被单个密码错误的容器拖垮：打不开的容器被略过，其余照常分组。
    // 两个可解密容器的明文相同，因此应报一组批内重复，且不含密码错误的那个。
    let preflight = service
        .preflight_import_pvlt(
            &containers,
            &SecretString::from(PASSWORD),
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(preflight.files_total, 3);
    assert_eq!(preflight.duplicate_groups.len(), 1, "{preflight:?}");
    assert_eq!(
        preflight.duplicate_groups[0].paths,
        vec![containers[0].clone(), containers[1].clone()]
    );
    let report = service
        .import_pvlt_paths(
            &containers,
            SecretString::from(PASSWORD),
            [0; 16],
            false,
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    // 逐文件独立成败：两个成功、一个跳过，任务仍算完成（ADR-0036 决策 3）。
    assert_eq!(report.imported, 2, "{:?}", report.skipped);
    assert_eq!(report.skipped.len(), 1);
    assert!(!report.cancelled);
    let names: Vec<String> = service
        .list_assets(&AssetQuery {
            limit: 10,
            ..AssetQuery::default()
        })
        .unwrap()
        .assets
        .into_iter()
        .map(|asset| asset.name.to_string())
        .collect();
    assert!(names.contains(&"batch-a.bin".to_owned()), "{names:?}");
    assert!(names.contains(&"batch-b.bin".to_owned()), "{names:?}");
}

#[test]
fn batch_pvlt_import_skips_duplicates_by_plaintext_hash() {
    use secrecy::SecretString;

    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let journal = vault_io::CleanupJournal::open(temp.path().join("cleanup.journal")).unwrap();
    let pvlt_dir = temp.path().join("pvlt");
    fs::create_dir_all(&pvlt_dir).unwrap();
    let bytes: Vec<u8> = (0..512).map(|index| (index % 251) as u8).collect();
    // 两份明文完全相同、文件名不同的容器：应只导入一个。
    let mut containers = Vec::new();
    for name in ["dup-a.bin", "dup-b.bin"] {
        containers.push(
            vault_engine::encrypt_stream(
                std::io::Cursor::new(&bytes),
                name,
                bytes.len() as u64,
                &pvlt_dir,
                SecretString::from(PASSWORD),
                &journal,
                "create-pvlt",
                |_| {},
                &CancellationToken::default(),
            )
            .unwrap(),
        );
    }
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Dedup", PASSWORD)
        .unwrap();

    // 预检应报告这是一组重复（同一批内明文相同）。
    let preflight = service
        .preflight_import_pvlt(
            &containers,
            &SecretString::from(PASSWORD),
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(preflight.duplicate_groups.len(), 1, "{preflight:?}");
    assert_eq!(preflight.duplicate_groups[0].paths.len(), 2);

    // 跳过重复时只导入一个，另一个记为跳过。
    let report = service
        .import_pvlt_paths(
            &containers,
            SecretString::from(PASSWORD),
            [0; 16],
            true,
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(report.imported, 1, "{:?}", report.skipped);
    assert_eq!(report.skipped.len(), 1);

    // 再次导入同一批并跳过重复：全部跳过，不产生新资产。
    let report = service
        .import_pvlt_paths(
            &containers,
            SecretString::from(PASSWORD),
            [0; 16],
            true,
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(report.imported, 0, "{:?}", report.skipped);
    assert_eq!(report.skipped.len(), 2);
    assert_eq!(
        service
            .list_assets(&AssetQuery {
                limit: 10,
                ..AssetQuery::default()
            })
            .unwrap()
            .assets
            .len(),
        1
    );
}

#[test]
fn pvlt_import_export_roundtrip_is_v1_compatible() {
    use secrecy::SecretString;

    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let source = temp.path().join("source.bin");
    let bytes: Vec<u8> = (0..1024 * 1024 + 17)
        .map(|index| (index % 251) as u8)
        .collect();
    write_file(&source, &bytes);
    let journal = vault_io::CleanupJournal::open(temp.path().join("cleanup.journal")).unwrap();
    let pvlt_dir = temp.path().join("pvlt");
    fs::create_dir_all(&pvlt_dir).unwrap();
    let pvlt_path = vault_engine::encrypt_stream(
        std::io::Cursor::new(&bytes),
        "source.bin",
        bytes.len() as u64,
        &pvlt_dir,
        SecretString::from(PASSWORD),
        &journal,
        "create-pvlt",
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();

    let service = ManagerService::new();
    service.create_vault(temp.path(), "Pvlt", PASSWORD).unwrap();
    service
        .import_pvlt(
            &pvlt_path,
            SecretString::from(PASSWORD),
            [0; 16],
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    let asset = service
        .list_assets(&AssetQuery {
            limit: 10,
            ..AssetQuery::default()
        })
        .unwrap()
        .assets[0]
        .clone();
    let reader = service.open_object_reader(&hex(&asset.object_id)).unwrap();
    assert_eq!(&*reader.read_range(0, bytes.len() as u64).unwrap(), &bytes);

    let export_dir = temp.path().join("export-pvlt");
    fs::create_dir_all(&export_dir).unwrap();
    let report = service
        .export_assets_pvlt(
            &[asset.asset_id],
            SecretString::from("export password"),
            &export_dir,
            &journal,
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(report.exported, 1, "{:?}", report.skipped);
    let exported = export_dir.join("source.bin.pvault");
    assert!(exported.exists());
    let restore_dir = temp.path().join("restore");
    fs::create_dir_all(&restore_dir).unwrap();
    let preflight = vault_engine::preflight_decrypt(
        &exported,
        SecretString::from("export password"),
        None,
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    vault_engine::decrypt_file(
        preflight,
        &restore_dir,
        &journal,
        "restore-pvlt",
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(fs::read(restore_dir.join("source.bin")).unwrap(), bytes);
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
