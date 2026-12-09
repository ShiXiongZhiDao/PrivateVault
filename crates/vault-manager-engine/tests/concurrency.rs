#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::fs;
use std::sync::{Arc, Barrier, mpsc};
use std::time::Duration;

use vault_manager_engine::{AssetQuery, ImportOptions, ManagerService};
use vault_security::CancellationToken;

#[test]
fn import_does_not_hold_the_session_state_lock() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let source = temp.path().join("source.bin");
    fs::write(&source, b"data").unwrap();
    let service = Arc::new(ManagerService::new());
    service
        .create_vault(temp.path(), "Concurrent", "correct horse battery staple")
        .unwrap();

    let barrier = Arc::new(Barrier::new(2));
    let import_barrier = Arc::clone(&barrier);
    let import_service = Arc::clone(&service);
    let import = std::thread::spawn(move || {
        let mut first = true;
        import_service
            .import_files(
                std::slice::from_ref(&source),
                [0; 16],
                ImportOptions::default(),
                &mut |_| {
                    if first {
                        first = false;
                        import_barrier.wait();
                    }
                },
                &CancellationToken::default(),
            )
            .unwrap();
    });

    barrier.wait();
    let (sender, receiver) = mpsc::channel();
    let read_service = Arc::clone(&service);
    std::thread::spawn(move || {
        let page = read_service
            .list_assets(&AssetQuery {
                limit: 10,
                ..AssetQuery::default()
            })
            .unwrap();
        sender.send(page.total).unwrap();
    });
    assert_eq!(receiver.recv_timeout(Duration::from_secs(2)).unwrap(), 0);
    import.join().unwrap();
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
}
