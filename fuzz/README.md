# Parser fuzz targets

This is an isolated Cargo workspace for the PVLT V1 parser, checked-length APIs, and Manager PVMH/PVM1/PVO1/PVT1 format parsers. It is independent of the application workspace and lockfile.

## Prerequisites

- Rust nightly and `cargo-fuzz`.
- Microsoft C++ build tools with the matching `clang_rt.asan_dynamic-x86_64.dll` available on `PATH`.

From a Visual Studio developer PowerShell on this machine, the ASan runtime directory can be added with:

```powershell
$env:Path = "$(Split-Path (Get-Command link.exe).Source);$env:Path"
```

## Run

```powershell
cargo +nightly fuzz run parse_header -- -max_total_time=60
cargo +nightly fuzz run inspect_container -- -max_total_time=60
cargo +nightly fuzz run parse_metadata -- -max_total_time=60
cargo +nightly fuzz run parse_footer -- -max_total_time=60
cargo +nightly fuzz run checked_lengths -- -max_total_time=60
cargo +nightly fuzz run parse_manager_format -- -max_total_time=60
```

Generated corpora and crash artifacts stay under `fuzz/corpus/` and `fuzz/artifacts/` and are ignored by Git. A clean exit means no crash was found during that bounded run; it is not proof that the parser is vulnerability-free. If the matching ASan runtime is unavailable, `--sanitizer none` still runs libFuzzer coverage but must be reported as a non-ASan campaign.
