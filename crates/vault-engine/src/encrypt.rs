use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use secrecy::zeroize::Zeroizing;
use secrecy::{ExposeSecret, SecretString};
use vault_crypto::{
    ALGORITHM_SUITE_ID, ChunkContext, FORMAT_VERSION, KdfParams, derive_kek, derive_subkeys,
    encrypt_chunk, encrypt_metadata_with_nonce, generate_dek, hmac_sha256, metadata_aad,
    random_array, sha256, wrap_aad, wrap_dek,
};
use vault_format::{FOOTER_LEN, Footer, Header, MAX_PLAINTEXT_LEN, Metadata, chunk_count};
use vault_io::{CleanupJournal, FilenameMode, TempFile, ensure_available, output_filename};
use vault_security::{Result, VaultError};

use crate::{CancellationToken, Progress, ProgressStage, verify_open_container};

pub struct EncryptRequest {
    pub input_path: PathBuf,
    pub output_directory: PathBuf,
    pub filename_mode: FilenameMode,
    pub password: SecretString,
}

/// 批次共享 KDF 上下文（ADR-0035）：整批共用同一随机 salt，只执行一次 Argon2id。
/// 每个文件仍各自生成独立 DEK，`wrap_aad` 含 `file_id`，故各文件的 DEK 包装密钥
/// 实际上互不相同；容器格式不变，单个产物与逐文件加密逐字节同构。
pub struct BatchKek {
    salt: [u8; 16],
    kek: Zeroizing<[u8; 32]>,
}

impl BatchKek {
    /// 生成批次 salt 并派生一次 KEK。该 salt 会写入批次内每个文件的 Header。
    pub fn derive(password: SecretString) -> Result<Self> {
        let salt = random_array::<16>()?;
        let kek = derive_kek(password, KdfParams::DEFAULT, &salt)?;
        Ok(Self {
            salt,
            kek: Zeroizing::new(**kek.expose_secret()),
        })
    }

    fn salt(&self) -> [u8; 16] {
        self.salt
    }

    fn kek(&self) -> &[u8; 32] {
        &self.kek
    }
}

pub fn encrypt_file(
    request: EncryptRequest,
    journal: &CleanupJournal,
    task_id: &str,
    progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<PathBuf> {
    encrypt_file_with_batch(request, journal, task_id, None, progress, cancel)
}

/// 批量加密入口（ADR-0035）：`batch` 为 `Some` 时复用整批共享 salt 与 KEK。
/// 目标已存在时返回 `AlreadyExists`，由批量调度层转为「跳过」而非整批失败。
pub fn encrypt_file_with_batch(
    request: EncryptRequest,
    journal: &CleanupJournal,
    task_id: &str,
    batch: Option<&BatchKek>,
    progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<PathBuf> {
    cancel.check()?;
    let input =
        vault_io::open_source_file(request.input_path.as_os_str()).map_err(VaultError::from)?;
    let input_metadata = input.metadata().map_err(VaultError::from)?;
    if !input_metadata.is_file() || input_metadata.len() > MAX_PLAINTEXT_LEN {
        return Err(VaultError::InvalidInput(
            "input is not a supported regular file",
        ));
    }
    let total = input_metadata.len();
    let original_filename = request
        .input_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(VaultError::InvalidInput("input filename is not UTF-8"))?
        .to_owned();
    let output_name = output_filename(
        request
            .input_path
            .file_name()
            .ok_or(VaultError::InvalidInput("missing filename"))?,
        request.filename_mode,
    )?;
    let target = request.output_directory.join(output_name);
    if target.exists() {
        return Err(VaultError::AlreadyExists);
    }
    let tags = chunk_count(total)?
        .checked_mul(16)
        .ok_or(VaultError::MalformedContainer)?;
    let required = total
        .checked_add(tags)
        .and_then(|value| value.checked_add(1_264 + FOOTER_LEN as u64))
        .and_then(|value| value.checked_add(16 * 1024 * 1024))
        .ok_or(VaultError::ResourceExhausted)?;
    ensure_available(&request.output_directory, required)?;

    encrypt_stream_to(
        input,
        &original_filename,
        total,
        &target,
        &request.output_directory,
        &request.password,
        batch,
        journal,
        task_id,
        progress,
        cancel,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn encrypt_stream<R: std::io::Read>(
    source: R,
    original_filename: &str,
    total: u64,
    output_directory: &Path,
    password: SecretString,
    journal: &CleanupJournal,
    task_id: &str,
    progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<PathBuf> {
    encrypt_stream_with_batch(
        source,
        original_filename,
        total,
        output_directory,
        &password,
        None,
        journal,
        task_id,
        progress,
        cancel,
    )
}

/// 批量加密入口（ADR-0035）：`batch` 为 `Some` 时复用整批共享的 salt 与 KEK，
/// 跳过本次 Argon2id；每个文件仍生成独立 DEK 与独立 `file_id`。
#[allow(clippy::too_many_arguments)]
pub fn encrypt_stream_with_batch<R: std::io::Read>(
    source: R,
    original_filename: &str,
    total: u64,
    output_directory: &Path,
    password: &SecretString,
    batch: Option<&BatchKek>,
    journal: &CleanupJournal,
    task_id: &str,
    progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<PathBuf> {
    cancel.check()?;
    if original_filename.is_empty()
        || original_filename == "."
        || original_filename == ".."
        || original_filename.contains(['/', '\\'])
        || Path::new(original_filename)
            .file_name()
            .and_then(|name| name.to_str())
            != Some(original_filename)
    {
        return Err(VaultError::InvalidInput(
            "original filename must be a single path component",
        ));
    }
    let output_name = output_filename(
        std::ffi::OsStr::new(original_filename),
        FilenameMode::PreserveOriginal,
    )?;
    let target = output_directory.join(output_name);
    if target.exists() {
        return Err(VaultError::AlreadyExists);
    }
    let tags = chunk_count(total)?
        .checked_mul(16)
        .ok_or(VaultError::MalformedContainer)?;
    let required = total
        .checked_add(tags)
        .and_then(|value| value.checked_add(1_264 + FOOTER_LEN as u64))
        .and_then(|value| value.checked_add(16 * 1024 * 1024))
        .ok_or(VaultError::ResourceExhausted)?;
    ensure_available(output_directory, required)?;
    encrypt_stream_to(
        source,
        original_filename,
        total,
        &target,
        output_directory,
        password,
        batch,
        journal,
        task_id,
        progress,
        cancel,
    )
}

#[allow(clippy::too_many_arguments)]
fn encrypt_stream_to<R: Read>(
    mut source: R,
    original_filename: &str,
    total: u64,
    target: &Path,
    output_directory: &Path,
    password: &SecretString,
    batch: Option<&BatchKek>,
    journal: &CleanupJournal,
    task_id: &str,
    mut progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<PathBuf> {
    let count = chunk_count(total)?;
    let dek = generate_dek()?;
    // 批次共享 salt+KEK 时沿用批次值；单文件路径仍随机生成 salt 并现场派生。
    let owned_kek;
    let (salt, kek): ([u8; 16], &[u8; 32]) = match batch {
        Some(batch) => (batch.salt(), batch.kek()),
        None => {
            let salt = random_array::<16>()?;
            owned_kek = derive_kek(password.clone(), KdfParams::DEFAULT, &salt)?;
            (salt, &**owned_kek.expose_secret())
        }
    };
    let file_id = random_array::<16>()?;
    let nonce_prefix = random_array::<16>()?;
    let metadata_nonce = random_array::<24>()?;
    cancel.check()?;
    let wrap = wrap_aad(
        FORMAT_VERSION,
        ALGORITHM_SUITE_ID,
        1,
        KdfParams::DEFAULT,
        &salt,
        &file_id,
    );
    let wrapped = wrap_dek(kek, dek.expose_secret(), &wrap)?;
    let subkeys = derive_subkeys(dek.expose_secret())?;
    let metadata = Metadata::new(original_filename.to_owned(), total)?.encode()?;
    let metadata_ciphertext_len = metadata
        .len()
        .checked_add(16)
        .ok_or(VaultError::ResourceExhausted)?;
    let header_len = 210usize
        .checked_add(metadata_ciphertext_len)
        .ok_or(VaultError::MalformedContainer)?;
    let mut header = Header {
        version: FORMAT_VERSION,
        length: header_len as u32,
        suite_id: ALGORITHM_SUITE_ID,
        kdf_id: 1,
        params: KdfParams::DEFAULT,
        salt,
        file_id,
        nonce_prefix,
        wrap_nonce: wrapped.nonce,
        wrapped_dek: *wrapped.ciphertext,
        metadata_nonce,
        metadata_ciphertext: vec![0; metadata_ciphertext_len],
        header_mac: [0; 32],
    };
    let core = header.core_bytes()?;
    let metadata_aad = metadata_aad(FORMAT_VERSION, ALGORITHM_SUITE_ID, &file_id, &core)?;
    header.metadata_ciphertext = encrypt_metadata_with_nonce(
        subkeys.metadata(),
        &metadata_nonce,
        &metadata_aad,
        &metadata,
    )?
    .to_vec();
    let mut header_input = core.to_vec();
    header_input.extend_from_slice(&header.metadata_ciphertext);
    header.header_mac = hmac_sha256(subkeys.header(), &header_input)?;
    let header_bytes = header.encode()?;
    let header_digest = sha256(&header_bytes);
    let context = ChunkContext {
        nonce_prefix,
        file_id,
        header_digest,
    };

    let mut temp = TempFile::create(output_directory, journal, task_id)?;
    temp.write_all(&header_bytes).map_err(VaultError::from)?;
    let mut processed = 0u64;
    for index in 0..count {
        cancel.check()?;
        let plaintext_len = vault_format::chunk_plaintext_len(total, index)?;
        let mut plaintext = Zeroizing::new(vec![0u8; plaintext_len]);
        source
            .read_exact(&mut plaintext)
            .map_err(map_source_length)?;
        let ciphertext = encrypt_chunk(subkeys.chunk(), &context, index, &plaintext)?;
        temp.write_all(&ciphertext).map_err(VaultError::from)?;
        processed = processed
            .checked_add(plaintext_len as u64)
            .ok_or(VaultError::MalformedContainer)?;
        progress(Progress {
            stage: ProgressStage::Encrypting,
            processed_bytes: processed,
            total_bytes: total,
        });
    }
    cancel.check()?;
    let mut extra = [0u8; 1];
    match source.read(&mut extra) {
        Ok(0) => {}
        Ok(_) => return Err(source_length_error()),
        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
            return Err(source_length_error());
        }
        Err(error) => return Err(VaultError::Io(error)),
    }
    let mut footer = Footer {
        version: 1,
        chunk_count: count,
        total_plaintext_length: total,
        header_digest,
        mac: [0; 32],
    };
    let footer_bytes = footer.encode()?;
    footer.mac = hmac_sha256(subkeys.footer(), &footer_bytes[..60])?;
    temp.write_all(&footer.encode()?)
        .map_err(VaultError::from)?;
    temp.sync()?;
    cancel.check()?;
    progress(Progress {
        stage: ProgressStage::Publishing,
        processed_bytes: processed,
        total_bytes: processed,
    });
    publish_verified_temp(temp, target, password.clone(), cancel)?;
    Ok(target.to_owned())
}

fn map_source_length(error: std::io::Error) -> VaultError {
    if error.kind() == std::io::ErrorKind::UnexpectedEof {
        source_length_error()
    } else {
        VaultError::Io(error)
    }
}

fn source_length_error() -> VaultError {
    VaultError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        "source length does not match the declared total",
    ))
}

fn publish_verified_temp(
    mut temp: TempFile,
    target: &Path,
    password: SecretString,
    cancel: &CancellationToken,
) -> Result<()> {
    let check = temp.file_mut()?.try_clone().map_err(|error| {
        VaultError::Io(std::io::Error::new(
            error.kind(),
            "failed to clone temporary file handle",
        ))
    })?;
    verify_open_container(check, password, None, |_| {}, cancel)?;
    temp.publish(target, cancel).map_err(|error| match error {
        VaultError::Io(source) => VaultError::Io(std::io::Error::new(
            source.kind(),
            "publication failed after authenticated self-check",
        )),
        other => other,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use std::fs;

    struct TestDir(std::path::PathBuf);

    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "pvlt-encrypt-self-check-{}",
                vault_crypto::random_hex::<16>().unwrap()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// ADR-0035：批次共享 salt 时，每个文件的产物仍必须可被同一密码独立解密；
    /// 且各文件 Header 的 salt 相同、`file_id`（进而 DEK 包装 AAD）不同。
    #[test]
    fn batch_shared_salt_keeps_each_file_independently_decryptable() {
        use vault_format::parse_header;

        let dir = TestDir::new();
        let journal = CleanupJournal::open(dir.0.join("cleanup.journal")).unwrap();
        let password = SecretString::from("Batch🔐");
        let batch = BatchKek::derive(password.clone()).unwrap();
        let cancel = CancellationToken::default();
        let mut headers = Vec::new();
        let mut containers = Vec::new();
        for name in ["one.bin", "two.bin"] {
            let source = dir.0.join(name);
            fs::write(&source, name.as_bytes()).unwrap();
            let target = encrypt_file_with_batch(
                EncryptRequest {
                    input_path: source,
                    output_directory: dir.0.clone(),
                    filename_mode: FilenameMode::PreserveOriginal,
                    password: password.clone(),
                },
                &journal,
                name,
                Some(&batch),
                |_| {},
                &cancel,
            )
            .unwrap();
            let bytes = fs::read(&target).unwrap();
            let length = u32::from_be_bytes(bytes[6..10].try_into().unwrap()) as usize;
            headers.push(parse_header(&bytes[..length]).unwrap());
            containers.push(target);
        }

        // 同批共享 salt，但 file_id 必须不同（故 wrap_aad 与 DEK 包装各不相同）。
        assert_eq!(headers[0].salt, headers[1].salt);
        assert_ne!(headers[0].file_id, headers[1].file_id);

        // 每个容器都能用同一密码单独解密，证明单文件产物与逐文件加密同构。
        for container in &containers {
            let preflight =
                crate::preflight_decrypt(container, password.clone(), None, |_| {}, &cancel)
                    .unwrap();
            assert_eq!(preflight.original_file_length(), 7);
        }
    }

    #[test]
    fn structurally_valid_temp_with_corrupt_chunk_is_not_published() {
        let dir = TestDir::new();
        let journal = CleanupJournal::open(dir.0.join("cleanup.journal")).unwrap();
        let source = dir.0.join("source.bin");
        fs::write(&source, b"authenticated payload").unwrap();
        let output_dir = dir.0.join("valid");
        fs::create_dir(&output_dir).unwrap();
        let container = encrypt_file(
            EncryptRequest {
                input_path: source,
                output_directory: output_dir,
                filename_mode: FilenameMode::PreserveOriginal,
                password: SecretString::from("Correct🔐"),
            },
            &journal,
            "valid",
            |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
        let mut bytes = fs::read(&container).unwrap();
        let header_len = u32::from_be_bytes(bytes[6..10].try_into().unwrap()) as usize;
        bytes[header_len] ^= 1;
        let mut temp = TempFile::create(&dir.0, &journal, "tampered").unwrap();
        temp.write_all(&bytes).unwrap();
        temp.sync().unwrap();
        let target = dir.0.join("tampered-output.pvault");

        let result = publish_verified_temp(
            temp,
            &target,
            SecretString::from("Correct🔐"),
            &CancellationToken::default(),
        );

        assert!(matches!(
            result,
            Err(VaultError::PasswordOrIntegrityFailure)
        ));
        assert!(!target.exists());
        assert!(vault_io::pending_temp_files(&journal).unwrap().is_empty());
    }

    #[test]
    fn corrupt_temp_container_is_authenticated_before_publication() {
        let dir = TestDir::new();
        let journal = CleanupJournal::open(dir.0.join("cleanup.journal")).unwrap();
        let mut temp = TempFile::create(&dir.0, &journal, "self-check").unwrap();
        temp.write_all(b"not a complete PVLT container").unwrap();
        temp.sync().unwrap();
        let target = dir.0.join("secret.bin.pvault");

        let result = publish_verified_temp(
            temp,
            &target,
            SecretString::from("Correct🔐"),
            &CancellationToken::default(),
        );

        assert!(matches!(result, Err(VaultError::MalformedContainer)));
        assert!(!target.exists());
        assert!(vault_io::pending_temp_files(&journal).unwrap().is_empty());
    }
}
