#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;

use image::{ExtendedColorType, ImageEncoder};
use vault_manager_engine::{AssetQuery, DocumentKind, ImportOptions, ManagerService};
use vault_security::{CancellationToken, VaultError};
use zip::write::SimpleFileOptions;

const PASSWORD: &str = "correct horse battery staple";

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut output = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut output);
        for (name, bytes) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }
    output.into_inner()
}

fn import(service: &ManagerService, directory: &Path, name: &str, bytes: &[u8]) -> [u8; 16] {
    let path = directory.join(name);
    fs::write(&path, bytes).unwrap();
    service
        .import_files(
            std::slice::from_ref(&path),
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
        .asset_id
}

fn png(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let pixels: Vec<u8> = (0..width * height).flat_map(|_| color).collect();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&pixels, width, height, ExtendedColorType::Rgb8)
        .unwrap();
    bytes
}

fn epub(cover: Option<&[u8]>, illustration: &[u8]) -> Vec<u8> {
    let cover_item = cover
        .map(|_| r#"<item id="cover" href="Images/cover.png" media-type="image/png" properties="cover-image"/>"#)
        .unwrap_or_default();
    let opf = format!(
        r#"<package><manifest><item id="illustration" href="Images/illustration.png" media-type="image/png"/>{cover_item}<item id="chapter" href="Text/chapter.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="chapter"/></spine></package>"#
    );
    let mut entries = vec![
        (
            "META-INF/container.xml",
            br#"<container><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.as_slice(),
        ),
        ("OEBPS/content.opf", opf.as_bytes()),
        ("OEBPS/Text/chapter.xhtml", b"<html><body>Chapter</body></html>"),
        ("OEBPS/Images/illustration.png", illustration),
    ];
    if let Some(cover) = cover {
        entries.push(("OEBPS/Images/cover.png", cover));
    }
    zip(&entries)
}

fn hex_id(bytes: [u8; 16]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn assert_encrypted_thumbnail(
    service: &ManagerService,
    asset_id: [u8; 16],
    thumb_id: [u8; 16],
    dimensions: (u16, u16),
    color: [u8; 3],
) {
    let thumbnail = service.get_asset_thumbnail(&asset_id).unwrap();
    assert_eq!(thumbnail.mime, "image/jpeg");
    assert_eq!((thumbnail.width, thumbnail.height), dimensions);
    assert!(thumbnail.jpeg.starts_with(&[0xff, 0xd8]));
    let decoded = image::load_from_memory(&thumbnail.jpeg).unwrap().to_rgb8();
    assert_eq!(
        decoded.dimensions(),
        (u32::from(dimensions.0), u32::from(dimensions.1))
    );
    let pixel = decoded
        .get_pixel(u32::from(dimensions.0) / 2, u32::from(dimensions.1) / 2)
        .0;
    let dominant = color
        .iter()
        .enumerate()
        .max_by_key(|(_, channel)| **channel)
        .map(|(index, _)| index)
        .unwrap();
    for (index, channel) in pixel.iter().enumerate() {
        if index == dominant {
            assert!(*channel > 180, "{pixel:?}");
        } else {
            assert!(*channel < 80, "{pixel:?}");
        }
    }

    let vault_path = service.get_vault_status().path.unwrap();
    let stored = fs::read(
        vault_path
            .join("thumbs")
            .join(format!("{}.pvt", hex_id(thumb_id))),
    )
    .unwrap();
    assert_eq!(&stored[..4], b"PVT1");
    assert_ne!(&stored[..2], &[0xff, 0xd8]);
    assert_eq!(stored.len(), 89 + thumbnail.jpeg.len() + 16);
    assert_eq!(
        service.get_asset_detail(&asset_id).unwrap().thumb_id,
        thumb_id
    );
}

#[test]
fn cbz_first_page_generates_encrypted_thumbnail() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Comics", PASSWORD)
        .unwrap();
    let first = png(640, 360, [0xe0, 0x20, 0x20]);
    let second = png(300, 600, [0x20, 0xe0, 0x20]);
    let comic = zip(&[("002.png", &second), ("001.png", &first)]);
    let asset_id = import(&service, temp.path(), "comic.cbz", &comic);

    let generated = service.generate_thumbnail(&asset_id).unwrap();
    assert!(!generated.replaced);
    assert_eq!((generated.width, generated.height), (480, 270));
    assert_encrypted_thumbnail(
        &service,
        asset_id,
        generated.thumb_id,
        (480, 270),
        [0xe0, 0x20, 0x20],
    );
}

#[test]
fn epub_opf_cover_generates_encrypted_thumbnail() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Books", PASSWORD)
        .unwrap();
    let cover = png(300, 600, [0x20, 0xe0, 0x20]);
    let illustration = png(640, 360, [0xe0, 0x20, 0x20]);
    let book = epub(Some(&cover), &illustration);
    let asset_id = import(&service, temp.path(), "book.epub", &book);
    assert_eq!(
        service
            .get_asset_document(&asset_id)
            .unwrap()
            .cover
            .unwrap()
            .name,
        "OEBPS/Images/cover.png"
    );

    let generated = service.generate_thumbnail(&asset_id).unwrap();
    assert_eq!((generated.width, generated.height), (240, 480));
    assert_encrypted_thumbnail(
        &service,
        asset_id,
        generated.thumb_id,
        (240, 480),
        [0x20, 0xe0, 0x20],
    );

    let vault_path = service.get_vault_status().path.unwrap();
    service.lock_vault().unwrap();
    service.open_vault(&vault_path, PASSWORD).unwrap();
    assert_encrypted_thumbnail(
        &service,
        asset_id,
        generated.thumb_id,
        (240, 480),
        [0x20, 0xe0, 0x20],
    );
}

#[test]
fn document_thumbnail_failures_are_isolated_and_bounded() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Documents", PASSWORD)
        .unwrap();
    let page = png(640, 360, [0xe0, 0x20, 0x20]);
    let cover = png(300, 600, [0x20, 0xe0, 0x20]);
    let comic_id = import(
        &service,
        temp.path(),
        "valid.cbz",
        &zip(&[("001.png", &page)]),
    );
    let book_id = import(
        &service,
        temp.path(),
        "valid.epub",
        &epub(Some(&cover), &page),
    );
    let invalid_cbz_id = import(&service, temp.path(), "invalid.cbz", b"not a zip");
    let invalid_page_id = import(
        &service,
        temp.path(),
        "invalid-page.cbz",
        &zip(&[("001.png", b"not an image"), ("002.png", &page)]),
    );
    let oversized_page_id = import(
        &service,
        temp.path(),
        "oversized.cbz",
        &zip(&[
            ("001.png", &png(8193, 1, [0xe0, 0x20, 0x20])),
            ("002.png", &page),
        ]),
    );
    let no_cover_id = import(&service, temp.path(), "no-cover.epub", &epub(None, &page));
    let invalid_cover_id = import(
        &service,
        temp.path(),
        "invalid-cover.epub",
        &epub(Some(b"not an image"), &page),
    );

    let generation = service.get_vault_info().unwrap().manifest_generation;
    assert!(matches!(
        service.generate_thumbnail(&oversized_page_id),
        Err(VaultError::ManagerLimit)
    ));
    assert_eq!(
        service.get_vault_info().unwrap().manifest_generation,
        generation
    );

    let report = service
        .generate_thumbnails(&[
            invalid_cbz_id,
            comic_id,
            invalid_page_id,
            book_id,
            oversized_page_id,
            no_cover_id,
            invalid_cover_id,
            comic_id,
        ])
        .unwrap();
    assert_eq!(report.generated, 2);
    assert_eq!(
        report.failed,
        vec![
            invalid_cbz_id,
            invalid_page_id,
            oversized_page_id,
            no_cover_id,
            invalid_cover_id,
        ]
    );
    assert_eq!(
        service.get_vault_info().unwrap().manifest_generation,
        generation + 1
    );
    for asset_id in [comic_id, book_id] {
        assert_ne!(
            service.get_asset_detail(&asset_id).unwrap().thumb_id,
            [0; 16]
        );
        assert!(service.get_asset_thumbnail(&asset_id).is_ok());
    }
    for asset_id in [
        invalid_cbz_id,
        invalid_page_id,
        oversized_page_id,
        no_cover_id,
        invalid_cover_id,
    ] {
        assert_eq!(
            service.get_asset_detail(&asset_id).unwrap().thumb_id,
            [0; 16]
        );
        assert!(service.get_asset_thumbnail(&asset_id).is_err());
    }
    let vault_path = service.get_vault_status().path.unwrap();
    assert_eq!(fs::read_dir(vault_path.join("thumbs")).unwrap().count(), 2);
    assert_eq!(fs::read_dir(vault_path.join(".tmp")).unwrap().count(), 0);
}

#[test]
fn cbz_and_epub_resources_use_whitelists_and_sanitizers() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Documents", PASSWORD)
        .unwrap();
    let cbz = zip(&[
        ("001.png", b"one"),
        ("002.png", b"two"),
        ("notes.txt", b"ignored"),
    ]);
    let cbz_id = import(&service, temp.path(), "comic.cbz", &cbz);
    let epub = zip(&[
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", br#"<container><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#),
        ("OEBPS/content.opf", br#"<package><manifest><item id="c1" href="Text/ch1.xhtml" media-type="application/xhtml+xml"/><item id="css" href="Styles/style.css" media-type="text/css"/><item id="img" href="Images/photo.png" media-type="image/png" properties="cover-image"/></manifest><spine><itemref idref="c1"/></spine></package>"#),
        ("OEBPS/Text/ch1.xhtml", br#"<html><body><script>alert(1)</script><h1>Safe</h1><img src="https://evil.test/x.png" onerror="evil()"><img src="../Images/photo.png"></body></html>"#),
        ("OEBPS/Styles/style.css", b"body { background: url(https://evil.test/x.png); }"),
        ("OEBPS/Images/photo.png", b"image"),
    ]);
    let epub_id = import(&service, temp.path(), "book.epub", &epub);

    let cbz_info = service.get_asset_document(&cbz_id).unwrap();
    assert_eq!(cbz_info.kind, DocumentKind::Cbz);
    assert_eq!(cbz_info.entries.len(), 2);
    assert_eq!(
        &*service
            .read_asset_document_resource(&cbz_id, "001.png")
            .unwrap()
            .bytes,
        b"one"
    );
    assert!(matches!(
        service.read_asset_document_resource(&cbz_id, "notes.txt"),
        Err(VaultError::ManagerUnsupported)
    ));

    let epub_info = service.get_asset_document(&epub_id).unwrap();
    assert_eq!(epub_info.kind, DocumentKind::Epub);
    assert_eq!(epub_info.entries.len(), 1);
    assert!(epub_info.cover.is_some());
    let chapter = service
        .read_asset_document_resource(&epub_id, "OEBPS/Text/ch1.xhtml")
        .unwrap();
    let html = std::str::from_utf8(&chapter.bytes).unwrap();
    assert!(html.contains("Safe"));
    assert!(html.contains("../Images/photo.png"));
    assert!(!html.contains("script"));
    assert!(!html.contains("evil.test"));
    assert!(!html.contains("onerror"));
    assert!(matches!(
        service.read_asset_document_resource(&epub_id, "OEBPS/Styles/style.css"),
        Err(VaultError::ManagerUnsupported)
    ));
}
