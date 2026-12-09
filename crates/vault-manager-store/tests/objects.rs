#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::collections::HashSet;
use std::io::{self, Read};

use vault_manager_store::{VaultStore, create_vault, open_vault};

const OBJECT_ID: &str = "00112233445566778899aabbccddeeff";
const THUMB_ID: &str = "ffeeddccbbaa99887766554433221100";

#[test]
fn object_and_thumbnail_publish_read_list_and_delete() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let layout = create_vault(temp.path(), "Objects", |_| {
        Ok((b"header".to_vec(), b"manifest".to_vec()))
    })
    .unwrap();
    let store = open_vault(layout.root()).unwrap();
    store
        .publish_object(OBJECT_ID, b"encrypted object bytes")
        .unwrap();
    let mut file = store.open_object_file(OBJECT_ID).unwrap();
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"encrypted object bytes");
    assert_eq!(store.list_object_ids().unwrap(), vec![OBJECT_ID.to_owned()]);

    store
        .publish_thumbnail(THUMB_ID, b"encrypted thumbnail")
        .unwrap();
    assert_eq!(
        store.read_thumbnail(THUMB_ID).unwrap(),
        b"encrypted thumbnail"
    );
    assert_eq!(
        store.list_thumbnail_ids().unwrap(),
        vec![THUMB_ID.to_owned()]
    );

    let orphans = store
        .find_orphans(&HashSet::new(), &HashSet::new())
        .unwrap();
    assert_eq!(orphans.objects, vec![OBJECT_ID.to_owned()]);
    assert_eq!(orphans.thumbnails, vec![THUMB_ID.to_owned()]);
    let referenced = HashSet::from([OBJECT_ID.to_owned()]);
    assert!(
        store
            .find_orphans(&referenced, &HashSet::new())
            .unwrap()
            .objects
            .is_empty()
    );

    drop(file);
    store.delete_object(OBJECT_ID).unwrap();
    store.delete_thumbnail(THUMB_ID).unwrap();
    assert!(store.list_object_ids().unwrap().is_empty());
    assert!(store.list_thumbnail_ids().unwrap().is_empty());
}

#[test]
fn object_publish_never_overwrites_and_stream_mismatch_cleans_temp() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let layout = create_vault(temp.path(), "NoReplace", |_| {
        Ok((b"header".to_vec(), b"manifest".to_vec()))
    })
    .unwrap();
    let store = VaultStore::open(layout.root()).unwrap();
    store.publish_object(OBJECT_ID, b"first").unwrap();
    assert!(store.publish_object(OBJECT_ID, b"second").is_err());
    assert_eq!(
        store
            .open_object_file(OBJECT_ID)
            .unwrap()
            .metadata()
            .unwrap()
            .len(),
        5
    );

    assert!(
        store
            .publish_object_stream("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 10, &b"short"[..])
            .is_err()
    );
    assert!(
        !store
            .object_path("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            .unwrap()
            .exists()
    );
    assert!(
        store
            .list_object_ids()
            .unwrap()
            .iter()
            .all(|id| id != "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
}

struct FailingReader;

impl Read for FailingReader {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("synthetic read failure"))
    }
}

#[test]
fn object_stream_failure_leaves_no_published_object() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let layout = create_vault(temp.path(), "Fail", |_| {
        Ok((b"header".to_vec(), b"manifest".to_vec()))
    })
    .unwrap();
    let store = open_vault(layout.root()).unwrap();
    assert!(
        store
            .publish_object_stream(OBJECT_ID, 100, FailingReader)
            .is_err()
    );
    assert!(!store.object_path(OBJECT_ID).unwrap().exists());
    assert!(store.list_object_ids().unwrap().is_empty());
}
