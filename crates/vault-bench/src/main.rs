use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
use std::thread;
use std::time::{Duration, Instant};

use secrecy::SecretString;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vault_crypto::{KdfParams, derive_kek, random_array};
use vault_engine::{
    CancellationToken, EncryptRequest, ProgressStage, decrypt_file, encrypt_file,
    preflight_decrypt, verify_container,
};
use vault_io::{CleanupJournal, FilenameMode, pending_temp_files};
use vault_security::VaultError;

struct WorkDir {
    path: PathBuf,
    keep: bool,
}

impl WorkDir {
    fn new(parent: &Path, keep: bool) -> Result<Self, Box<dyn std::error::Error>> {
        fs::create_dir_all(parent)?;
        loop {
            let path = parent.join(format!("pvlt-bench-{}", hex(&random_array::<16>()?)));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, keep }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        }
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn parse_args() -> Result<(u64, PathBuf, bool), Box<dyn std::error::Error>> {
    let mut size_gib = 1u64;
    let mut parent = std::env::temp_dir();
    let mut keep = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--size-gib" => size_gib = args.next().ok_or("missing --size-gib value")?.parse()?,
            "--work-dir" => parent = PathBuf::from(args.next().ok_or("missing --work-dir value")?),
            "--keep" => keep = true,
            "--help" => {
                println!("Usage: vault-benchmark [--size-gib N] [--work-dir PATH] [--keep]");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }
    if size_gib == 0 || size_gib > 16 {
        return Err("size must be between 1 and 16 GiB".into());
    }
    Ok((size_gib, parent, keep))
}

fn sha256_file(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

fn median_seconds(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn kdf_metric(params: KdfParams, runs: usize) -> Result<Value, Box<dyn std::error::Error>> {
    let password = SecretString::from("PrivateVault-Benchmark-2026!");
    let salt = random_array::<16>()?;
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let started = Instant::now();
        let _kek = derive_kek(password.clone(), params, &salt)?;
        samples.push(started.elapsed().as_secs_f64());
    }
    Ok(json!({
        "memoryKib": params.memory_kib,
        "iterations": params.iterations,
        "parallelism": params.parallelism,
        "runs": runs,
        "medianSeconds": median_seconds(&mut samples),
        "samplesSeconds": samples,
    }))
}

#[cfg(windows)]
fn peak_working_set_bytes() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // The Win32 call writes only into our initialized counter buffer.
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    if ok == 0 {
        0
    } else {
        counters.PeakWorkingSetSize as u64
    }
}

#[cfg(not(windows))]
fn peak_working_set_bytes() -> u64 {
    0
}

#[cfg(windows)]
fn process_cpu_seconds() -> Result<Option<f64>, Box<dyn std::error::Error>> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    let mut creation_time = FILETIME::default();
    let mut exit_time = FILETIME::default();
    let mut kernel_time = FILETIME::default();
    let mut user_time = FILETIME::default();
    // GetProcessTimes writes all four values into our initialized buffers.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation_time,
            &mut exit_time,
            &mut kernel_time,
            &mut user_time,
        )
    };
    if ok == 0 {
        let error = std::io::Error::last_os_error();
        return Err(
            std::io::Error::new(error.kind(), format!("GetProcessTimes failed: {error}")).into(),
        );
    }

    let filetime_units =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    let cpu_units = filetime_units(kernel_time) + filetime_units(user_time);
    Ok(Some(cpu_units as f64 / 10_000_000.0))
}

#[cfg(not(windows))]
fn process_cpu_seconds() -> Result<Option<f64>, Box<dyn std::error::Error>> {
    Ok(None)
}

fn cpu_utilization_percent(
    started: Option<f64>,
    finished: Option<f64>,
    total_wall_seconds: f64,
) -> Option<f64> {
    match (started, finished) {
        (Some(started), Some(finished)) if total_wall_seconds > 0.0 && finished >= started => {
            Some((finished - started) / total_wall_seconds * 100.0)
        }
        _ => None,
    }
}

fn operation_metric(bytes: u64, elapsed: Duration) -> Value {
    let seconds = elapsed.as_secs_f64();
    json!({
        "elapsedSeconds": seconds,
        "throughputMibPerSecond": if seconds > 0.0 { bytes as f64 / 1024.0 / 1024.0 / seconds } else { 0.0 },
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (size_gib, parent, keep) = parse_args()?;
    let benchmark_started = Instant::now();
    let cpu_started = process_cpu_seconds()?;
    let bytes = size_gib
        .checked_mul(1024 * 1024 * 1024)
        .ok_or("size overflow")?;
    let work = WorkDir::new(&parent, keep)?;
    let source = work.path.join("benchmark-source.bin");
    let encrypted_dir = work.path.join("encrypted");
    let restored_dir = work.path.join("restored");
    let cancel_dir = work.path.join("cancel");
    fs::create_dir(&encrypted_dir)?;
    fs::create_dir(&restored_dir)?;
    fs::create_dir(&cancel_dir)?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&source)?
        .set_len(bytes)?;
    let journal = CleanupJournal::open(work.path.join("cleanup.journal"))?;
    let password = SecretString::from("PrivateVault-Benchmark-2026!");
    let source_hash = sha256_file(&source)?;

    let default_kdf = kdf_metric(KdfParams::DEFAULT, 5)?;
    let high_kdf = kdf_metric(
        KdfParams {
            memory_kib: 262_144,
            iterations: 3,
            parallelism: 1,
        },
        3,
    )?;

    let progress_events = Arc::new(AtomicUsize::new(0));
    let encrypt_events = progress_events.clone();
    let started = Instant::now();
    let container = encrypt_file(
        EncryptRequest {
            input_path: source.clone(),
            output_directory: encrypted_dir.clone(),
            filename_mode: FilenameMode::PreserveOriginal,
            password: password.clone(),
        },
        &journal,
        "benchmark-encrypt",
        move |_| {
            encrypt_events.fetch_add(1, Ordering::Relaxed);
        },
        &CancellationToken::default(),
    )?;
    let encrypt = operation_metric(bytes, started.elapsed());
    let encrypt_progress_events = progress_events.load(Ordering::Relaxed);

    let started = Instant::now();
    verify_container(
        &container,
        password.clone(),
        None,
        |_| {},
        &CancellationToken::default(),
    )?;
    let verify = operation_metric(bytes, started.elapsed());

    let started = Instant::now();
    let preflight = preflight_decrypt(
        &container,
        password.clone(),
        None,
        |_| {},
        &CancellationToken::default(),
    )?;
    let restored = decrypt_file(
        preflight,
        &restored_dir,
        &journal,
        "benchmark-decrypt",
        |_| {},
        &CancellationToken::default(),
    )?;
    let decrypt = operation_metric(bytes, started.elapsed());
    let restored_hash = sha256_file(&restored)?;
    if source_hash != restored_hash {
        return Err(VaultError::PasswordOrIntegrityFailure.into());
    }

    let cancel = CancellationToken::default();
    let callback_cancel = cancel.clone();
    let (sender, receiver) = mpsc::channel();
    let cancel_journal = journal.clone();
    let cancel_output = cancel_dir.clone();
    let cancel_result = thread::scope(|scope| {
        let worker = scope.spawn(move || {
            encrypt_file(
                EncryptRequest {
                    input_path: source.clone(),
                    output_directory: cancel_output,
                    filename_mode: FilenameMode::Random,
                    password,
                },
                &cancel_journal,
                "benchmark-cancel",
                move |progress| {
                    if progress.stage == ProgressStage::Encrypting {
                        let _ = sender.send(());
                    }
                },
                &callback_cancel,
            )
        });
        if receiver.recv_timeout(Duration::from_secs(300)).is_err() {
            cancel.cancel();
            let _ = worker.join();
            return Err("cancellation benchmark did not reach streaming".into());
        }
        let cancel_started = Instant::now();
        cancel.cancel();
        let result = worker.join().map_err(|_| VaultError::ResourceExhausted)?;
        Ok::<_, Box<dyn std::error::Error>>((cancel_started.elapsed(), result))
    })?;
    if !matches!(cancel_result.1, Err(VaultError::Cancelled)) {
        return Err("cancellation benchmark did not end cancelled".into());
    }
    if fs::read_dir(&cancel_dir)?.next().is_some() {
        return Err("cancellation benchmark left an output file".into());
    }
    if !pending_temp_files(&journal)?.is_empty() {
        return Err("cancellation benchmark left a journal entry".into());
    }

    let total_wall_seconds = benchmark_started.elapsed().as_secs_f64();
    let cpu_finished = process_cpu_seconds()?;
    let cpu_utilization_percent =
        cpu_utilization_percent(cpu_started, cpu_finished, total_wall_seconds);

    let report = json!({
        "productVersion": env!("CARGO_PKG_VERSION"),
        "platform": std::env::consts::OS,
        "architecture": std::env::consts::ARCH,
        "sizeGiB": size_gib,
        "plaintextBytes": bytes,
        "containerBytes": fs::metadata(&container)?.len(),
        "sourceSha256": source_hash,
        "restoredSha256": restored_hash,
        "kdfDefault": default_kdf,
        "kdfHigh256MiB": high_kdf,
        "encrypt": encrypt,
        "verify": verify,
        "decryptIncludesPreflight": decrypt,
        "encryptProgressEvents": encrypt_progress_events,
        "cancelLatencySeconds": cancel_result.0.as_secs_f64(),
        "totalWallSeconds": total_wall_seconds,
        "cpuUtilizationPercent": cpu_utilization_percent,
        "peakWorkingSetBytes": peak_working_set_bytes(),
        "workDirectory": work.path,
        "kept": keep,
    });
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    serde_json::to_writer_pretty(&mut output, &report)?;
    output.write_all(b"\n")?;
    output.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::cpu_utilization_percent;

    #[test]
    fn cpu_utilization_uses_process_cpu_delta_over_wall_time() {
        assert_eq!(
            cpu_utilization_percent(Some(4.0), Some(7.0), 2.0),
            Some(150.0)
        );
    }

    #[test]
    fn cpu_utilization_is_null_without_process_measurements() {
        assert_eq!(cpu_utilization_percent(None, None, 2.0), None);
        assert_eq!(cpu_utilization_percent(None, Some(7.0), 2.0), None);
    }

    #[test]
    fn cpu_utilization_rejects_invalid_time_ranges() {
        assert_eq!(cpu_utilization_percent(Some(4.0), Some(7.0), 0.0), None);
        assert_eq!(cpu_utilization_percent(Some(7.0), Some(4.0), 2.0), None);
    }
}
