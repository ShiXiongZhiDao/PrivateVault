#![forbid(unsafe_code)]

use std::sync::Arc;

use vault_manager_format::Asset;
use vault_manager_media::document::{open_cbz, open_epub};
use vault_manager_media::{
    CbzDocument, DocumentEntry, EpubDocument, VaultReader, document_content_type,
    sanitize_epub_css, sanitize_epub_html,
};
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::search::{asset_category, hex_lower};
use crate::session::VaultSession;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DocumentKind {
    Cbz,
    Epub,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocumentInfo {
    pub kind: DocumentKind,
    pub entries: Vec<DocumentEntry>,
    pub cover: Option<DocumentEntry>,
}

pub struct DocumentResource {
    pub mime: &'static str,
    pub bytes: Zeroizing<Vec<u8>>,
}

impl VaultSession {
    pub(crate) fn open_asset_document(&self, asset_id: &[u8; 16]) -> Result<DocumentInfo> {
        let asset = self.get_asset(asset_id)?;
        if asset.deleted {
            return Err(VaultError::InvalidInput("asset is in Trash"));
        }
        let reader = self.open_reader(&hex_lower(&asset.object_id))?;
        open_document_info(&reader, &asset)
    }

    pub(crate) fn open_preview_document(
        &self,
        token: &str,
        asset_id: [u8; 16],
    ) -> Result<DocumentInfo> {
        if self.preview_asset_id(token)? != asset_id {
            return Err(VaultError::ManagerSessionExpired);
        }
        let asset = self.get_asset(&asset_id)?;
        let reader = self.preview_reader(token)?;
        open_document_info(&reader, &asset)
    }

    pub(crate) fn read_asset_document_thumbnail_image(
        &self,
        asset_id: &[u8; 16],
    ) -> Result<Zeroizing<Vec<u8>>> {
        let asset = self.get_asset(asset_id)?;
        if asset.deleted {
            return Err(VaultError::InvalidInput("asset is in Trash"));
        }
        let reader = self.open_reader(&hex_lower(&asset.object_id))?;
        match asset_category(&asset) {
            "comic" => {
                let mut document: CbzDocument = open_cbz(&reader)?;
                let page = document
                    .pages()
                    .first()
                    .cloned()
                    .ok_or(VaultError::ManagerUnsupported)?;
                document.read_entry(&page)
            }
            "novel" => {
                let mut document: EpubDocument = open_epub(&reader)?;
                let cover = document
                    .cover()
                    .cloned()
                    .ok_or(VaultError::ManagerUnsupported)?;
                document.read_entry(&cover)
            }
            _ => Err(VaultError::ManagerUnsupported),
        }
    }

    pub(crate) fn read_asset_document_resource(
        &self,
        asset_id: &[u8; 16],
        path: &str,
    ) -> Result<DocumentResource> {
        let asset = self.get_asset(asset_id)?;
        if asset.deleted {
            return Err(VaultError::InvalidInput("asset is in Trash"));
        }
        let reader = self.open_reader(&hex_lower(&asset.object_id))?;
        read_document_resource(&reader, &asset, path)
    }

    pub(crate) fn read_preview_document_resource(
        &self,
        token: &str,
        asset_id: [u8; 16],
        path: &str,
    ) -> Result<DocumentResource> {
        if self.preview_asset_id(token)? != asset_id {
            return Err(VaultError::ManagerSessionExpired);
        }
        let asset = self.get_asset(&asset_id)?;
        let reader = self.preview_reader(token)?;
        read_document_resource(&reader, &asset, path)
    }
}

fn open_document_info(reader: &Arc<VaultReader>, asset: &Asset) -> Result<DocumentInfo> {
    match asset_category(asset) {
        "comic" => {
            let document = open_cbz(reader)?;
            Ok(DocumentInfo {
                kind: DocumentKind::Cbz,
                entries: document.pages().to_vec(),
                cover: document.pages().first().cloned(),
            })
        }
        "novel" => {
            let document = open_epub(reader)?;
            Ok(DocumentInfo {
                kind: DocumentKind::Epub,
                entries: document.spine().to_vec(),
                cover: document.cover().cloned(),
            })
        }
        _ => Err(VaultError::ManagerUnsupported),
    }
}

fn read_document_resource(
    reader: &Arc<VaultReader>,
    asset: &Asset,
    path: &str,
) -> Result<DocumentResource> {
    let (mime, bytes) = match asset_category(asset) {
        "comic" => {
            let mut document: CbzDocument = open_cbz(reader)?;
            let entry = document
                .pages()
                .iter()
                .find(|entry| entry.name == path)
                .cloned()
                .ok_or(VaultError::ManagerUnsupported)?;
            (document_content_type(path), document.read_entry(&entry)?)
        }
        "novel" => {
            let mut document: EpubDocument = open_epub(reader)?;
            let entry = document
                .resources()
                .iter()
                .chain(document.spine())
                .chain(document.cover())
                .find(|entry| entry.name == path)
                .cloned()
                .ok_or(VaultError::ManagerUnsupported)?;
            let bytes = document.read_entry(&entry)?;
            let mime = document_content_type(path);
            let bytes = match mime {
                "application/xhtml+xml" | "text/html" => {
                    let html =
                        std::str::from_utf8(&bytes).map_err(|_| VaultError::ManagerUnsupported)?;
                    Zeroizing::new(sanitize_epub_html(html).as_bytes().to_vec())
                }
                "text/css" => {
                    let css =
                        std::str::from_utf8(&bytes).map_err(|_| VaultError::ManagerUnsupported)?;
                    Zeroizing::new(sanitize_epub_css(css)?.as_bytes().to_vec())
                }
                _ => bytes,
            };
            (mime, bytes)
        }
        _ => return Err(VaultError::ManagerUnsupported),
    };
    Ok(DocumentResource { mime, bytes })
}
