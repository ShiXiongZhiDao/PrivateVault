#![forbid(unsafe_code)]

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

use vault_security::{Result, SafeError, VaultError};
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct CacheKey {
    object_id: [u8; 16],
    block_index: u64,
}

#[derive(Default)]
struct CacheInner {
    entries: VecDeque<(CacheKey, Zeroizing<Vec<u8>>)>,
    bytes: usize,
    in_flight: HashMap<CacheKey, Arc<InFlight>>,
}

#[derive(Clone)]
enum FlightOutcome {
    Ready(Zeroizing<Vec<u8>>),
    // VaultError is not Clone; its stable category and code can be shared safely.
    Failed(SafeError),
    Invalidated,
}

struct FlightState {
    outcome: Option<FlightOutcome>,
    #[cfg(test)]
    waiters: usize,
}

struct InFlight {
    state: Mutex<FlightState>,
    ready: Condvar,
}

impl InFlight {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(FlightState {
                outcome: None,
                #[cfg(test)]
                waiters: 0,
            }),
            ready: Condvar::new(),
        })
    }

    fn wait(&self) -> Result<Zeroizing<Vec<u8>>> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        #[cfg(test)]
        {
            state.waiters += 1;
        }
        let outcome = loop {
            if let Some(outcome) = state.outcome.clone() {
                break outcome;
            }
            state = self
                .ready
                .wait(state)
                .unwrap_or_else(|error| error.into_inner());
        };
        #[cfg(test)]
        {
            state.waiters -= 1;
        }
        drop(state);
        match outcome {
            FlightOutcome::Ready(bytes) => Ok(bytes),
            FlightOutcome::Failed(error) => Err(shared_error_to_vault_error(error)),
            FlightOutcome::Invalidated => Err(VaultError::ManagerSessionExpired),
        }
    }

    fn finish(&self, outcome: FlightOutcome) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if state.outcome.is_none() {
            state.outcome = Some(outcome);
        }
        self.ready.notify_all();
    }
}

struct InFlightGuard<'a> {
    cache: &'a BlockCache,
    key: CacheKey,
    flight: Arc<InFlight>,
    armed: bool,
}

impl InFlightGuard<'_> {
    fn finish(&mut self, result: Result<Zeroizing<Vec<u8>>>) -> Result<Zeroizing<Vec<u8>>> {
        let mut inner = self
            .cache
            .inner
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        self.armed = false;
        if !inner
            .in_flight
            .get(&self.key)
            .is_some_and(|flight| Arc::ptr_eq(flight, &self.flight))
        {
            drop(inner);
            return Err(VaultError::ManagerSessionExpired);
        }
        inner.in_flight.remove(&self.key);
        // Publication and invalidation serialize on the cache lock, preventing stale writes.
        match result {
            Ok(bytes) => {
                cache_put(&mut inner, self.cache, self.key, bytes.clone());
                self.flight.finish(FlightOutcome::Ready(bytes.clone()));
                Ok(bytes)
            }
            Err(error) => {
                let shared_error = error.safe_error();
                self.flight.finish(FlightOutcome::Failed(shared_error));
                Err(error)
            }
        }
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        // A panicking loader must not leave concurrent readers asleep indefinitely.
        if !self.armed {
            return;
        }
        let mut inner = self
            .cache
            .inner
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if inner
            .in_flight
            .get(&self.key)
            .is_some_and(|flight| Arc::ptr_eq(flight, &self.flight))
        {
            inner.in_flight.remove(&self.key);
            let error = VaultError::ManagerCorrupt.safe_error();
            self.flight.finish(FlightOutcome::Failed(error));
        }
    }
}

pub struct BlockCache {
    inner: Mutex<CacheInner>,
    max_bytes: usize,
    max_blocks_per_object: usize,
}

impl std::fmt::Debug for BlockCache {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BlockCache")
            .field("resident_bytes", &self.resident_bytes())
            .field("max_bytes", &self.max_bytes)
            .field("max_blocks_per_object", &self.max_blocks_per_object)
            .finish_non_exhaustive()
    }
}

impl BlockCache {
    pub fn new(max_bytes: usize, max_blocks_per_object: usize) -> Self {
        Self {
            inner: Mutex::new(CacheInner::default()),
            max_bytes,
            max_blocks_per_object,
        }
    }

    pub fn get(&self, object_id: &[u8; 16], block_index: u64) -> Option<Zeroizing<Vec<u8>>> {
        let key = CacheKey {
            object_id: *object_id,
            block_index,
        };
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        get_lru(&mut inner, key)
    }

    pub fn get_or_load(
        &self,
        object_id: &[u8; 16],
        block_index: u64,
        load: impl FnOnce() -> Result<Zeroizing<Vec<u8>>>,
    ) -> Result<Zeroizing<Vec<u8>>> {
        let key = CacheKey {
            object_id: *object_id,
            block_index,
        };
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(bytes) = get_lru(&mut inner, key) {
            return Ok(bytes);
        }
        if let Some(flight) = inner.in_flight.get(&key).cloned() {
            drop(inner);
            return flight.wait();
        }

        let flight = InFlight::new();
        inner.in_flight.insert(key, flight.clone());
        drop(inner);
        let mut guard = InFlightGuard {
            cache: self,
            key,
            flight,
            armed: true,
        };
        let result = load();
        guard.finish(result)
    }

    pub fn put(&self, object_id: &[u8; 16], block_index: u64, bytes: Zeroizing<Vec<u8>>) {
        let key = CacheKey {
            object_id: *object_id,
            block_index,
        };
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        cache_put(&mut inner, self, key, bytes);
    }

    pub fn remove_object_keep_flights(&self, object_id: &[u8; 16]) {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        let mut retained = VecDeque::with_capacity(inner.entries.len());
        let mut bytes = 0usize;
        for (key, value) in inner.entries.drain(..) {
            if key.object_id == *object_id {
                continue;
            }
            bytes += value.len();
            retained.push_back((key, value));
        }
        inner.entries = retained;
        inner.bytes = bytes;
    }

    pub fn remove_object(&self, object_id: &[u8; 16]) {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        let mut retained = VecDeque::with_capacity(inner.entries.len());
        let mut bytes = 0usize;
        for (key, value) in inner.entries.drain(..) {
            if key.object_id == *object_id {
                continue;
            }
            bytes += value.len();
            retained.push_back((key, value));
        }
        inner.entries = retained;
        inner.bytes = bytes;
        invalidate_flights(&mut inner, |key| key.object_id == *object_id);
    }

    pub fn clear(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        inner.entries.clear();
        inner.bytes = 0;
        invalidate_flights(&mut inner, |_| true);
    }

    pub fn resident_bytes(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .bytes
    }

    #[cfg(test)]
    pub(crate) fn in_flight_waiters(
        &self,
        object_id: &[u8; 16],
        block_index: u64,
    ) -> Option<usize> {
        let key = CacheKey {
            object_id: *object_id,
            block_index,
        };
        let inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        inner.in_flight.get(&key).map(|flight| {
            flight
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .waiters
        })
    }
}

fn get_lru(inner: &mut CacheInner, key: CacheKey) -> Option<Zeroizing<Vec<u8>>> {
    let position = inner
        .entries
        .iter()
        .position(|(cached_key, _)| *cached_key == key)?;
    let (_, bytes) = inner.entries.remove(position)?;
    inner.bytes = inner.bytes.saturating_sub(bytes.len());
    inner.entries.push_back((key, bytes.clone()));
    inner.bytes += bytes.len();
    Some(bytes)
}

fn cache_put(inner: &mut CacheInner, cache: &BlockCache, key: CacheKey, bytes: Zeroizing<Vec<u8>>) {
    if cache.max_bytes == 0 || cache.max_blocks_per_object == 0 || bytes.len() > cache.max_bytes {
        return;
    }
    if let Some(position) = inner
        .entries
        .iter()
        .position(|(cached_key, _)| *cached_key == key)
    {
        let Some((_, old)) = inner.entries.remove(position) else {
            return;
        };
        inner.bytes = inner.bytes.saturating_sub(old.len());
    }
    while !inner.entries.is_empty()
        && (inner.bytes.saturating_add(bytes.len()) > cache.max_bytes
            || inner
                .entries
                .iter()
                .filter(|(cached_key, _)| cached_key.object_id == key.object_id)
                .count()
                >= cache.max_blocks_per_object)
    {
        let Some((_, evicted)) = inner.entries.pop_front() else {
            break;
        };
        inner.bytes = inner.bytes.saturating_sub(evicted.len());
    }
    inner.bytes += bytes.len();
    inner.entries.push_back((key, bytes));
}

fn invalidate_flights(inner: &mut CacheInner, matches: impl Fn(&CacheKey) -> bool) {
    let invalidated: Vec<_> = inner
        .in_flight
        .extract_if(|key, _| matches(key))
        .map(|(_, flight)| flight)
        .collect();
    for flight in invalidated {
        flight.finish(FlightOutcome::Invalidated);
    }
}

fn shared_error_to_vault_error(error: SafeError) -> VaultError {
    match error.code {
        1_000 => VaultError::PasswordOrIntegrityFailure,
        2_000 => VaultError::UnsupportedFormat,
        2_001 => VaultError::UnsupportedKdfParameters,
        3_000 => VaultError::MalformedContainer,
        4_000 | 4_001 => VaultError::Io(std::io::Error::other(error.category)),
        5_000 => VaultError::ResourceExhausted,
        6_000 => VaultError::Cancelled,
        7_000 | 7_001 => VaultError::InvalidInput("shared cache load failed"),
        8_001 => VaultError::ManagerLocked,
        8_002 => VaultError::ManagerBusy,
        8_003 => VaultError::ManagerWrongPassword,
        8_004 => VaultError::ManagerUnsupported,
        8_005 => VaultError::ManagerCorrupt,
        8_006 => VaultError::ManagerLimit,
        8_007 => VaultError::ManagerPathNotAllowed,
        8_008 => VaultError::ManagerSessionExpired,
        8_009 => VaultError::ManagerTargetExists,
        8_010 => VaultError::ManagerLockConflict,
        _ => VaultError::ManagerCorrupt,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    const TEST_TIMEOUT: Duration = Duration::from_secs(5);

    fn wait_for_waiters(cache: &BlockCache, key: CacheKey, expected: usize) {
        let deadline = Instant::now() + TEST_TIMEOUT;
        loop {
            if cache.in_flight_waiters(&key.object_id, key.block_index) == Some(expected) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for cache waiter"
            );
            thread::yield_now();
        }
    }

    #[test]
    fn lru_evicts_and_reuses_blocks() {
        let cache = BlockCache::new(8, 2);
        let object = [1u8; 16];
        cache.put(&object, 0, Zeroizing::new(vec![1u8; 4]));
        cache.put(&object, 1, Zeroizing::new(vec![2u8; 4]));
        assert_eq!(cache.resident_bytes(), 8);
        assert!(cache.get(&object, 0).is_some());
        cache.put(&object, 2, Zeroizing::new(vec![3u8; 4]));
        assert!(cache.get(&object, 1).is_none());
        assert!(cache.get(&object, 0).is_some());
        assert!(cache.get(&object, 2).is_some());
        cache.remove_object(&object);
        assert_eq!(cache.resident_bytes(), 0);
    }

    #[test]
    fn concurrent_misses_share_one_load() {
        let cache = BlockCache::new(8, 1);
        let object = [1u8; 16];
        let key = CacheKey {
            object_id: object,
            block_index: 7,
        };
        let expected = vec![0x5a; 8];
        let loads = AtomicUsize::new(0);
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let release_rx = Mutex::new(release_rx);

        thread::scope(|scope| {
            let first = scope.spawn(|| {
                cache.get_or_load(&object, key.block_index, || {
                    loads.fetch_add(1, Ordering::SeqCst);
                    started_tx.send(()).unwrap();
                    release_rx
                        .lock()
                        .unwrap()
                        .recv_timeout(TEST_TIMEOUT)
                        .unwrap();
                    Ok(Zeroizing::new(expected.clone()))
                })
            });
            started_rx.recv_timeout(TEST_TIMEOUT).unwrap();
            let mut waiters = Vec::new();
            for _ in 0..3 {
                waiters.push(scope.spawn(|| {
                    cache.get_or_load(&object, key.block_index, || {
                        loads.fetch_add(1, Ordering::SeqCst);
                        Ok(Zeroizing::new(vec![0xff; 8]))
                    })
                }));
            }
            wait_for_waiters(&cache, key, 3);
            release_tx.send(()).unwrap();

            let first = first.join().unwrap().unwrap();
            assert_eq!(&*first, &expected);
            for waiter in waiters {
                let bytes = waiter.join().unwrap().unwrap();
                assert_eq!(&*bytes, &expected);
            }
        });

        assert_eq!(loads.load(Ordering::SeqCst), 1);
        assert_eq!(cache.resident_bytes(), 8);
        assert_eq!(&*cache.get(&object, key.block_index).unwrap(), &expected);
    }

    #[test]
    fn failed_load_wakes_waiters_and_allows_retry() {
        let cache = BlockCache::new(8, 1);
        let object = [2u8; 16];
        let key = CacheKey {
            object_id: object,
            block_index: 0,
        };
        let loads = AtomicUsize::new(0);
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let release_rx = Mutex::new(release_rx);

        thread::scope(|scope| {
            let first = scope.spawn(|| {
                cache.get_or_load(&object, key.block_index, || {
                    loads.fetch_add(1, Ordering::SeqCst);
                    started_tx.send(()).unwrap();
                    release_rx
                        .lock()
                        .unwrap()
                        .recv_timeout(TEST_TIMEOUT)
                        .unwrap();
                    Err(VaultError::ManagerCorrupt)
                })
            });
            started_rx.recv_timeout(TEST_TIMEOUT).unwrap();
            let mut waiters = Vec::new();
            for _ in 0..3 {
                waiters.push(scope.spawn(|| {
                    cache.get_or_load(&object, key.block_index, || {
                        loads.fetch_add(1, Ordering::SeqCst);
                        Ok(Zeroizing::new(vec![0xff; 8]))
                    })
                }));
            }
            wait_for_waiters(&cache, key, 3);
            release_tx.send(()).unwrap();

            let first = first.join().unwrap().unwrap_err();
            assert_eq!(first.safe_error(), VaultError::ManagerCorrupt.safe_error());
            for waiter in waiters {
                let error = waiter.join().unwrap().unwrap_err();
                assert_eq!(error.safe_error(), VaultError::ManagerCorrupt.safe_error());
            }
        });

        assert_eq!(loads.load(Ordering::SeqCst), 1);
        assert_eq!(cache.resident_bytes(), 0);
        let bytes = cache
            .get_or_load(&object, key.block_index, || {
                loads.fetch_add(1, Ordering::SeqCst);
                Ok(Zeroizing::new(vec![0x33; 8]))
            })
            .unwrap();
        assert_eq!(&*bytes, &[0x33; 8]);
        assert_eq!(loads.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn removing_one_reader_keeps_shared_flights_alive() {
        let cache = BlockCache::new(8, 1);
        let object = [4u8; 16];
        let key = CacheKey {
            object_id: object,
            block_index: 0,
        };
        let expected = vec![0x6b; 8];
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let release_rx = Mutex::new(release_rx);

        thread::scope(|scope| {
            let first = scope.spawn(|| {
                cache.get_or_load(&object, key.block_index, || {
                    started_tx.send(()).unwrap();
                    release_rx
                        .lock()
                        .unwrap()
                        .recv_timeout(TEST_TIMEOUT)
                        .unwrap();
                    Ok(Zeroizing::new(expected.clone()))
                })
            });
            started_rx.recv_timeout(TEST_TIMEOUT).unwrap();
            let waiter = scope.spawn(|| {
                cache.get_or_load(&object, key.block_index, || {
                    panic!("waiter must share the in-flight load")
                })
            });
            wait_for_waiters(&cache, key, 1);
            cache.remove_object_keep_flights(&object);
            release_tx.send(()).unwrap();
            assert_eq!(&*first.join().unwrap().unwrap(), &expected);
            assert_eq!(&*waiter.join().unwrap().unwrap(), &expected);
        });
        assert_eq!(cache.resident_bytes(), 8);
    }

    #[test]
    fn invalidation_wakes_waiters_and_blocks_stale_publication() {
        let operations: [fn(&BlockCache, &[u8; 16]); 2] =
            [BlockCache::remove_object, |cache, _| cache.clear()];

        for operation in operations {
            let cache = BlockCache::new(8, 1);
            let object = [3u8; 16];
            let key = CacheKey {
                object_id: object,
                block_index: 0,
            };
            let loads = AtomicUsize::new(0);
            let (started_tx, started_rx) = mpsc::channel();
            let (release_tx, release_rx) = mpsc::channel();
            let release_rx = Mutex::new(release_rx);
            let (waiter_tx, waiter_rx) = mpsc::channel();
            let cache_ref = &cache;
            let loads_ref = &loads;

            thread::scope(|scope| {
                let first = scope.spawn(|| {
                    cache_ref.get_or_load(&object, key.block_index, || {
                        loads_ref.fetch_add(1, Ordering::SeqCst);
                        started_tx.send(()).unwrap();
                        release_rx
                            .lock()
                            .unwrap()
                            .recv_timeout(TEST_TIMEOUT)
                            .unwrap();
                        Ok(Zeroizing::new(vec![0x44; 8]))
                    })
                });
                started_rx.recv_timeout(TEST_TIMEOUT).unwrap();
                let mut waiters = Vec::new();
                for _ in 0..3 {
                    let waiter_tx = waiter_tx.clone();
                    waiters.push(scope.spawn(move || {
                        let result = cache_ref.get_or_load(&object, key.block_index, || {
                            loads_ref.fetch_add(1, Ordering::SeqCst);
                            Ok(Zeroizing::new(vec![0xff; 8]))
                        });
                        waiter_tx.send(result).unwrap();
                    }));
                }
                wait_for_waiters(&cache, key, 3);

                operation(&cache, &object);
                for _ in 0..3 {
                    let waiter = waiter_rx.recv_timeout(TEST_TIMEOUT).unwrap().unwrap_err();
                    assert_eq!(
                        waiter.safe_error(),
                        VaultError::ManagerSessionExpired.safe_error()
                    );
                }

                release_tx.send(()).unwrap();
                let first = first.join().unwrap().unwrap_err();
                assert_eq!(
                    first.safe_error(),
                    VaultError::ManagerSessionExpired.safe_error()
                );
                for waiter in waiters {
                    waiter.join().unwrap();
                }
            });

            assert_eq!(loads.load(Ordering::SeqCst), 1);
            assert_eq!(cache.resident_bytes(), 0);
            assert!(cache.in_flight_waiters(&object, key.block_index).is_none());
            cache
                .get_or_load(&object, key.block_index, || {
                    loads.fetch_add(1, Ordering::SeqCst);
                    Ok(Zeroizing::new(vec![0x55; 8]))
                })
                .unwrap();
            assert_eq!(loads.load(Ordering::SeqCst), 2);
        }
    }

    #[test]
    fn single_flight_results_obey_cache_limits() {
        let cache = BlockCache::new(6, 1);
        let object = [4u8; 16];
        cache
            .get_or_load(&object, 0, || Ok(Zeroizing::new(vec![1u8; 4])))
            .unwrap();
        cache
            .get_or_load(&object, 1, || Ok(Zeroizing::new(vec![2u8; 4])))
            .unwrap();
        assert!(cache.get(&object, 0).is_none());
        assert!(cache.get(&object, 1).is_some());
        assert_eq!(cache.resident_bytes(), 4);

        let oversized = cache
            .get_or_load(&object, 2, || Ok(Zeroizing::new(vec![3u8; 8])))
            .unwrap();
        assert_eq!(oversized.len(), 8);
        assert!(cache.get(&object, 2).is_none());
        assert!(cache.get(&object, 1).is_some());
        assert_eq!(cache.resident_bytes(), 4);
    }
}
