use std::env;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use blake2::{Blake2b512, Digest};
use ed25519_dalek::{Signer, SigningKey};
use semver::{Version, VersionReq};
use vault_components::{
    COMPONENT_ID, COMPONENT_KIND, COMPONENT_PLATFORM, CatalogComponent, CatalogVersion,
    ComponentCatalog, ComponentFile, ComponentManifest, License, MpvApi, PackageInfo, Upstream,
    sha256_hex,
};

const UPSTREAM_ARCHIVE: &str = "https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261111/mpv-dev-x86_64-20261111-git-bcde6b93cc.7z";
const UPSTREAM_ARCHIVE_SHA256: &str =
    "273c079b11ea5575822f972756f4c9a71149a5c10130353abeb8586738938452";
const RUNTIME_SHA256: &str = "88504ee5560942a955405e99dfb5971368e4cf851321f36565bf2a667271db1b";
const KEY_ID: &str = "DACBAEF7BEB83343";

fn main() {
    let args: Vec<String> = env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        Some("component") => match args.get(2).map(String::as_str) {
            Some("build") => build(&args),
            Some("catalog") => catalog(&args),
            _ => Err("usage: pv-xtask component build|catalog ...".into()),
        },
        _ => Err("usage: pv-xtask component build|catalog ...".into()),
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    let flag = format!("--{name}");
    args.iter()
        .position(|value| value == &flag)
        .and_then(|index| args.get(index + 1).cloned())
}

fn required(args: &[String], name: &str) -> Result<String, String> {
    arg(args, name).ok_or_else(|| format!("missing --{name}"))
}

fn build(args: &[String]) -> Result<(), String> {
    let runtime = PathBuf::from(required(args, "runtime-dll")?);
    let secret_key = PathBuf::from(required(args, "secret-key")?);
    let output =
        PathBuf::from(arg(args, "output-dir").unwrap_or_else(|| "release/components".into()));
    let version = Version::parse(&arg(args, "version").unwrap_or_else(|| "1.0.0".into()))
        .map_err(|error| error.to_string())?;
    let released_at = arg(args, "released-at").unwrap_or_else(|| "2026-11-29".into());
    let runtime_bytes = fs::read(&runtime).map_err(|error| error.to_string())?;
    if sha256_hex(&runtime_bytes) != RUNTIME_SHA256 {
        return Err("runtime DLL does not match the pinned upstream hash".into());
    }
    let license_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("licenses");
    let mut files = Vec::new();
    add_file(&mut files, "payload/libmpv-2.dll", &runtime_bytes)?;
    for name in [
        "COPYING.GPL-3.0",
        "COPYING.LGPLv2.1",
        "LICENSE.mpv",
        "LICENSE.ffmpeg",
    ] {
        let path = license_dir.join(name);
        let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        add_file(&mut files, &format!("licenses/{name}"), &bytes)?;
    }
    let manifest = ComponentManifest {
        schema: 1,
        id: COMPONENT_ID.into(),
        name: "视频组件".into(),
        version: version.clone(),
        kind: COMPONENT_KIND.into(),
        platform: COMPONENT_PLATFORM.into(),
        entry: "payload/libmpv-2.dll".into(),
        app_range: VersionReq::parse(">=2.0.0, <3.0.0").map_err(|error| error.to_string())?,
        mpv_api: MpvApi {
            major: 2,
            min_minor: 6,
        },
        capabilities: vec![
            "video.play".into(),
            "video.seek".into(),
            "video.subtitle.embedded".into(),
            "video.audio_tracks".into(),
            "video.thumbnail".into(),
        ],
        files,
        upstream: Upstream {
            libmpv_version: "0.42.0-38-gbcde6b93c".into(),
            ffmpeg_version: "N-128766-gcd4e96eb3".into(),
            build_id: "20261111-bcde6b93cc".into(),
            source_url: UPSTREAM_ARCHIVE.into(),
            fetched_at: "2026-11-11".into(),
        },
        licenses: vec![
            License {
                name: "GPL-3.0-or-later".into(),
                path: "licenses/COPYING.GPL-3.0".into(),
            },
            License {
                name: "mpv GPL".into(),
                path: "licenses/LICENSE.mpv".into(),
            },
            License {
                name: "FFmpeg LGPL/GPL".into(),
                path: "licenses/LICENSE.ffmpeg".into(),
            },
            License {
                name: "LGPL-2.1".into(),
                path: "licenses/COPYING.LGPLv2.1".into(),
            },
        ],
        released_at,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;
    let signature = sign_bytes(&manifest_bytes, &secret_key, "manifest.json")?;
    fs::create_dir_all(&output).map_err(|error| error.to_string())?;
    let package_path = output.join(format!("{COMPONENT_ID}-{version}.pvcomponent"));
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = || {
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
    };
    zip.start_file("manifest.json", options())
        .map_err(|error| error.to_string())?;
    zip.write_all(&manifest_bytes)
        .map_err(|error| error.to_string())?;
    zip.start_file("manifest.minisig", options())
        .map_err(|error| error.to_string())?;
    zip.write_all(signature.as_bytes())
        .map_err(|error| error.to_string())?;
    zip.start_file("payload/libmpv-2.dll", options())
        .map_err(|error| error.to_string())?;
    zip.write_all(&runtime_bytes)
        .map_err(|error| error.to_string())?;
    for name in [
        "COPYING.GPL-3.0",
        "COPYING.LGPLv2.1",
        "LICENSE.mpv",
        "LICENSE.ffmpeg",
    ] {
        let bytes = fs::read(license_dir.join(name)).map_err(|error| error.to_string())?;
        zip.start_file(format!("licenses/{name}"), options())
            .map_err(|error| error.to_string())?;
        zip.write_all(&bytes).map_err(|error| error.to_string())?;
    }
    let bytes = zip
        .finish()
        .map_err(|error| error.to_string())?
        .into_inner();
    fs::write(&package_path, &bytes).map_err(|error| error.to_string())?;
    write_release_metadata(&output, &package_path, &manifest, &bytes)?;
    println!("{}", package_path.display());
    Ok(())
}

fn add_file(files: &mut Vec<ComponentFile>, path: &str, bytes: &[u8]) -> Result<(), String> {
    files.push(ComponentFile {
        path: path.into(),
        size: bytes.len() as u64,
        sha256: sha256_hex(bytes),
    });
    Ok(())
}

fn catalog(args: &[String]) -> Result<(), String> {
    let package = PathBuf::from(required(args, "package")?);
    let secret_key = PathBuf::from(required(args, "secret-key")?);
    let output =
        PathBuf::from(arg(args, "output-dir").unwrap_or_else(|| "release/components".into()));
    let version = Version::parse(&arg(args, "version").unwrap_or_else(|| "1.0.0".into()))
        .map_err(|error| error.to_string())?;
    let sequence = arg(args, "sequence")
        .unwrap_or_else(|| "1".into())
        .parse::<u64>()
        .map_err(|error| error.to_string())?;
    let generated_at = arg(args, "generated-at").unwrap_or_else(|| "2026-11-29".into());
    let bytes = fs::read(&package).map_err(|error| error.to_string())?;
    let filename = package
        .file_name()
        .ok_or("invalid package filename")?
        .to_string_lossy();
    let url = format!(
        "https://github.com/ShiXiongZhiDao/PrivateVault/releases/download/media-engine-v{version}/{filename}"
    );
    let catalog = ComponentCatalog {
        schema: 1,
        sequence,
        generated_at,
        min_supported_version: Version::parse("1.0.0").map_err(|error| error.to_string())?,
        revoked_versions: Vec::new(),
        revoked_keys: Vec::new(),
        components: vec![CatalogComponent {
            id: COMPONENT_ID.into(),
            versions: vec![CatalogVersion {
                version,
                app_range: VersionReq::parse(">=2.0.0, <3.0.0")
                    .map_err(|error| error.to_string())?,
                mpv_api: MpvApi {
                    major: 2,
                    min_minor: 6,
                },
                platform: COMPONENT_PLATFORM.into(),
                package: PackageInfo {
                    url,
                    mirrors: Vec::new(),
                    size: bytes.len() as u64,
                    sha256: sha256_hex(&bytes),
                },
                released_at: "2026-11-29".into(),
                notes_url: None,
            }],
        }],
    };
    let raw = serde_json::to_vec_pretty(&catalog).map_err(|error| error.to_string())?;
    let signature = sign_bytes(&raw, &secret_key, "components.json")?;
    fs::create_dir_all(&output).map_err(|error| error.to_string())?;
    fs::write(output.join("components.json"), &raw).map_err(|error| error.to_string())?;
    fs::write(output.join("components.json.minisig"), signature)
        .map_err(|error| error.to_string())?;
    fs::write(
        output.join("SHA256SUMS.txt"),
        format!(
            "{}  {}\n{}  components.json\n",
            sha256_hex(&bytes),
            filename,
            sha256_hex(&raw)
        ),
    )
    .map_err(|error| error.to_string())?;
    println!("{}", output.join("components.json").display());
    Ok(())
}

fn write_release_metadata(
    output: &Path,
    package: &Path,
    manifest: &ComponentManifest,
    package_bytes: &[u8],
) -> Result<(), String> {
    let filename = package
        .file_name()
        .ok_or("invalid package filename")?
        .to_string_lossy();
    fs::write(
        output.join("SHA256SUMS.txt"),
        format!("{}  {}\n", sha256_hex(package_bytes), filename),
    )
    .map_err(|error| error.to_string())?;
    let sbom = serde_json::json!({
        "schema": 1,
        "component": manifest.id,
        "version": manifest.version,
        "dependencies": [
            { "name": "mpv", "version": manifest.upstream.libmpv_version, "license": "GPL-3.0-or-later", "source": manifest.upstream.source_url },
            { "name": "FFmpeg", "version": manifest.upstream.ffmpeg_version, "license": "LGPL-2.1-or-later / GPL build configuration", "source": "https://github.com/FFmpeg/FFmpeg" },
            { "name": "libass", "version": "bundled in upstream mpv build", "license": "ISC", "source": manifest.upstream.source_url },
            { "name": "libplacebo", "version": "bundled in upstream mpv build", "license": "LGPL-2.1-or-later", "source": manifest.upstream.source_url }
        ]
    });
    fs::write(
        output.join("SBOM.json"),
        serde_json::to_vec_pretty(&sbom).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    fs::write(output.join("THIRD_PARTY_NOTICES.txt"), "This component bundles mpv and FFmpeg from the pinned upstream Windows build. Full license texts are included in the component package. Source URLs and build identifiers are recorded in manifest.json and SBOM.json.\n").map_err(|error| error.to_string())?;
    let build = serde_json::json!({
        "upstream_archive": UPSTREAM_ARCHIVE,
        "upstream_archive_sha256": UPSTREAM_ARCHIVE_SHA256,
        "runtime_dll_sha256": RUNTIME_SHA256,
        "signing_key_id": KEY_ID,
        "built_at": "2026-11-29"
    });
    fs::write(
        output.join("BUILD_DEPENDENCIES.json"),
        serde_json::to_vec_pretty(&build).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn sign_bytes(bytes: &[u8], secret_key: &Path, filename: &str) -> Result<String, String> {
    let text = fs::read_to_string(secret_key)
        .map_err(|error| format!("{}: {error}", secret_key.display()))?;
    let encoded = text.lines().nth(1).ok_or("invalid minisign secret key")?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|error| error.to_string())?;
    if decoded.len() != 74 || &decoded[..2] != b"ED" {
        return Err("invalid minisign secret key".into());
    }
    let seed: [u8; 32] = decoded[10..42]
        .try_into()
        .map_err(|_| "invalid minisign seed")?;
    let signing = SigningKey::from_bytes(&seed);
    let digest = Blake2b512::digest(bytes);
    let signature = signing.sign(&digest);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let trusted_comment = format!("timestamp:{timestamp}\tfile:{filename}");
    let mut global_input = signature.to_bytes().to_vec();
    global_input.extend_from_slice(trusted_comment.as_bytes());
    let global = signing.sign(&global_input);
    let mut first = Vec::with_capacity(74);
    first.extend_from_slice(b"ED");
    first.extend_from_slice(&decoded[2..10]);
    first.extend_from_slice(&signature.to_bytes());
    Ok(format!(
        "untrusted comment: Private Vault component signature\n{}\ntrusted comment: {}\n{}\n",
        base64::engine::general_purpose::STANDARD.encode(first),
        trusted_comment,
        base64::engine::general_purpose::STANDARD.encode(global.to_bytes())
    ))
}
