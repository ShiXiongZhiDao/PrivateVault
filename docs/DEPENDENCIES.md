# P6 dependency inventory

Updated 2026-12-04 from the actual checked-in lockfiles (EPUB.js addition); the configured npmmirror audit endpoint unavailable for the new snapshot. Exact versions are lockfile versions, not manifest ranges. Peer-context suffixes are preserved separately for npm. The root Cargo lock includes all resolved target/platform packages; inclusion does not mean every package is linked into this Windows build.

## Provenance and coverage

| Input | SHA-256 | Locked package rows |
|---|---|---:|
| `Cargo.lock` | `c34ed6f00fd281535355c422801a7e13b785cd0027f1cee1ef6d3cbb9da86e82` | 533 (517 registry, 16 local workspace) |
| `apps/desktop/pnpm-lock.yaml` | `36a435e597ced592d3b1d5229c1e200edff04780e323616e76bdc30c09352325` | 199 |

- Cargo license/repository declarations come from cached manifests matched to the locked name/version via `cargo metadata --locked --offline`; 2 registry rows lack a declared upstream URL.
- npm license/repository declarations come from official registry metadata for the exact locked version; 0 rows lack a declared or retrievable upstream URL.
- SPDX expressions are reproduced as declared; they are not independently validated license texts. `Unconfirmed` is intentional where evidence is missing.
- Security advisory/audit coverage is **unconfirmed** unless separately evidenced. An audit snapshot is not proof that no vulnerabilities exist.
- Scope excludes the new isolated `fuzz/Cargo.lock` and `crates/vault-testkit/runner/Cargo.lock`; these were created for P6 tooling and do not alter the root lock. Registry metadata fetch failures this run: 0.

## Cargo (root lockfile)

| Package | Exact version | Declared license | Upstream repository | Evidence | Advisory/audit coverage |
|---|---|---|---|---|---|
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | <https://github.com/oyvindln/adler2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| aead | 0.6.1 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/traits> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| aho-corasick | 1.1.5 | Unlicense OR MIT | <https://github.com/BurntSushi/aho-corasick> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| alloc-no-stdlib | 3.0.0 | BSD-3-Clause | <https://github.com/dropbox/rust-alloc-no-stdlib> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| alloc-stdlib | 0.3.0 | BSD-3-Clause | <https://github.com/dropbox/rust-alloc-no-stdlib> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| android_system_properties | 0.1.6 | MIT OR Apache-2.0 | <https://github.com/nical/android_system_properties> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| anyhow | 1.0.105 | MIT OR Apache-2.0 | <https://github.com/dtolnay/anyhow> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| argon2 | 0.5.3 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/password-hashes/tree/master/argon2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| async-broadcast | 0.7.2 | MIT OR Apache-2.0 | <https://github.com/smol-rs/async-broadcast> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| async-channel | 2.5.0 | Apache-2.0 OR MIT | <https://github.com/smol-rs/async-channel> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| async-executor | 1.14.1 | Apache-2.0 OR MIT | <https://github.com/smol-rs/async-executor> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| async-io | 2.6.0 | Apache-2.0 OR MIT | <https://github.com/smol-rs/async-io> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| async-lock | 3.5.0 | Apache-2.0 OR MIT | <https://github.com/smol-rs/async-lock> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| async-process | 2.5.0 | Apache-2.0 OR MIT | <https://github.com/smol-rs/async-process> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| async-recursion | 1.2.0 | MIT OR Apache-2.0 | <https://github.com/dcchut/async-recursion> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| async-signal | 0.2.14 | Apache-2.0 OR MIT | <https://github.com/smol-rs/async-signal> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| async-task | 4.7.1 | Apache-2.0 OR MIT | <https://github.com/smol-rs/async-task> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| async-trait | 0.1.92 | MIT OR Apache-2.0 | <https://github.com/dtolnay/async-trait> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| atk | 0.18.2 | MIT | <https://github.com/gtk-rs/gtk3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| atk-sys | 0.18.2 | MIT | <https://github.com/gtk-rs/gtk3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| atomic-waker | 1.1.2 | Apache-2.0 OR MIT | <https://github.com/smol-rs/atomic-waker> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| autocfg | 1.5.1 | Apache-2.0 OR MIT | <https://github.com/cuviper/autocfg> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| base64 | 0.21.7 | MIT OR Apache-2.0 | <https://github.com/marshallpierce/rust-base64> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| base64 | 0.23.1 | MIT OR Apache-2.0 | <https://github.com/marshallpierce/rust-base64> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| base64ct | 1.8.3 | Apache-2.0 OR MIT | <https://github.com/RustCrypto/formats> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| bit-set | 0.11.1 | Apache-2.0 OR MIT | <https://github.com/contain-rs/bit-vec> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| bit-set | 0.8.0 | Apache-2.0 OR MIT | <https://github.com/contain-rs/bit-set> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| bit-vec | 0.10.2 | Apache-2.0 OR MIT | <https://github.com/contain-rs/bit-vec> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| bit-vec | 0.8.0 | Apache-2.0 OR MIT | <https://github.com/contain-rs/bit-vec> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| bitflags | 1.3.2 | MIT/Apache-2.0 | <https://github.com/bitflags/bitflags> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | <https://github.com/bitflags/bitflags> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| blake2 | 0.10.6 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/hashes> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/utils> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| block-buffer | 0.12.1 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/utils> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| block2 | 0.6.2 | MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| blocking | 1.7.0 | Apache-2.0 OR MIT | <https://github.com/smol-rs/blocking> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| brotli | 9.1.3 | BSD-3-Clause AND MIT | <https://github.com/dropbox/rust-brotli> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| brotli-decompressor | 6.4.0 | BSD-3-Clause/MIT | <https://github.com/dropbox/rust-brotli-decompressor> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| bs58 | 0.5.1 | MIT/Apache-2.0 | <https://github.com/Nullus157/bs58-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| bumpalo | 3.20.4 | MIT OR Apache-2.0 | <https://github.com/fitzgen/bumpalo> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/Lokathor/bytemuck> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| byteorder | 1.5.0 | Unlicense OR MIT | <https://github.com/BurntSushi/byteorder> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| bytes | 1.12.2 | MIT | <https://github.com/tokio-rs/bytes> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cairo-rs | 0.18.5 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cairo-sys-rs | 0.18.2 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| camino | 1.2.6 | MIT OR Apache-2.0 | <https://github.com/camino-rs/camino> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cargo-platform | 0.1.9 | MIT OR Apache-2.0 | <https://github.com/rust-lang/cargo> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cargo_metadata | 0.19.2 | MIT | <https://github.com/oli-obk/cargo_metadata> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cargo_toml | 1.0.1 | Apache-2.0 OR MIT | <https://gitlab.com/lib.rs/cargo_toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cc | 1.11.3 | MIT OR Apache-2.0 | <https://github.com/rust-lang/cc-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cesu8 | 1.1.0 | Apache-2.0/MIT | <https://github.com/emk/cesu8-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cfb | 0.14.0 | MIT | <https://github.com/mdsteele/rust-cfb> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cfg-expr | 0.15.8 | MIT OR Apache-2.0 | <https://github.com/EmbarkStudios/cfg-expr> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | <https://github.com/rust-lang/cfg-if> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| chacha20 | 0.10.2 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/stream-ciphers> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| chacha20poly1305 | 0.11.0 | Apache-2.0 OR MIT | <https://github.com/RustCrypto/AEADs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| chrono | 0.4.45 | MIT OR Apache-2.0 | <https://github.com/chronotope/chrono> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cipher | 0.5.2 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/traits> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cmov | 0.5.4 | Apache-2.0 OR MIT | <https://github.com/RustCrypto/utils> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| combine | 4.6.9 | MIT | <https://github.com/Marwes/combine> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| concurrent-queue | 2.5.0 | Apache-2.0 OR MIT | <https://github.com/smol-rs/concurrent-queue> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| const-oid | 0.10.3 | Apache-2.0 OR MIT | <https://github.com/RustCrypto/formats> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cookie | 0.18.3 | MIT OR Apache-2.0 | <https://github.com/SergioBenitez/cookie-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| core-foundation | 0.10.1 | MIT OR Apache-2.0 | <https://github.com/servo/core-foundation-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| core-foundation-sys | 0.8.7 | MIT OR Apache-2.0 | <https://github.com/servo/core-foundation-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| core-graphics | 0.25.0 | MIT OR Apache-2.0 | <https://github.com/servo/core-foundation-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| core-graphics-types | 0.2.0 | MIT OR Apache-2.0 | <https://github.com/servo/core-foundation-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/utils> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cpufeatures | 0.3.1 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/utils> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 | <https://github.com/srijs/rust-crc32fast> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 | <https://github.com/crossbeam-rs/crossbeam> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 | <https://github.com/crossbeam-rs/crossbeam> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/traits> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| crypto-common | 0.2.2 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/traits> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cssparser | 0.37.0 | MPL-2.0 | <https://github.com/servo/rust-cssparser> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cssparser | 0.38.0 | MPL-2.0 | <https://github.com/servo/rust-cssparser> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| cssparser-macros | 0.7.1 | MPL-2.0 | <https://github.com/servo/rust-cssparser> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| ctor | 1.0.14 | Apache-2.0 OR MIT | <https://github.com/mmastrac/linktime> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| ctutils | 0.4.8 | Apache-2.0 OR MIT | <https://github.com/RustCrypto/utils> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| darling | 0.24.1 | MIT | <https://github.com/TedDriggs/darling> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| darling_core | 0.24.1 | MIT | <https://github.com/TedDriggs/darling> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| darling_macro | 0.24.1 | MIT | <https://github.com/TedDriggs/darling> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dbus | 0.9.12 | Apache-2.0/MIT | <https://github.com/diwic/dbus-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| deranged | 0.5.9 | MIT OR Apache-2.0 | <https://github.com/jhpratt/deranged> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| derive_more | 2.1.1 | MIT | <https://github.com/JelteF/derive_more> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| derive_more-impl | 2.1.1 | MIT | <https://github.com/JelteF/derive_more> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| digest | 0.10.7 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/traits> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| digest | 0.11.3 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/traits> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dirs | 7.0.0 | MIT OR Apache-2.0 | <https://codeberg.org/dirs/dirs-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dirs-sys | 0.5.0 | MIT OR Apache-2.0 | <https://github.com/dirs-dev/dirs-sys-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dispatch2 | 0.3.1 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 | <https://github.com/yaahc/displaydoc> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dlopen2 | 0.8.2 | MIT | <https://github.com/OpenByteDev/dlopen2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dlopen2_derive | 0.4.3 | MIT | <https://github.com/OpenByteDev/dlopen2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dom_query | 0.28.0 | MIT | <https://github.com/niklak/dom_query> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dom_query | 0.30.0 | MIT | <https://github.com/niklak/dom_query> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dpi | 0.1.2 | Apache-2.0 AND MIT | <https://github.com/rust-windowing/winit> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dtoa | 1.0.11 | MIT OR Apache-2.0 | <https://github.com/dtolnay/dtoa> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dtoa-short | 0.3.5 | MPL-2.0 | <https://github.com/upsuper/dtoa-short> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dunce | 1.0.5 | CC0-1.0 OR MIT-0 OR Apache-2.0 | <https://gitlab.com/kornelski/dunce> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| dyn-clone | 1.0.20 | MIT OR Apache-2.0 | <https://github.com/dtolnay/dyn-clone> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| embed-resource | 3.0.12 | MIT | <https://github.com/nabijaczleweli/rust-embed-resource> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| embed_plist | 1.2.2 | MIT OR Apache-2.0 | <https://github.com/nvzqz/embed-plist-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| endi | 1.1.1 | MIT | <https://github.com/zeenix/endi> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| enumflags2 | 0.7.12 | MIT OR Apache-2.0 | <https://github.com/meithecatte/enumflags2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| enumflags2_derive | 0.7.12 | MIT OR Apache-2.0 | <https://github.com/meithecatte/enumflags2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | <https://github.com/indexmap-rs/equivalent> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| erased-serde | 0.4.11 | MIT OR Apache-2.0 | <https://github.com/dtolnay/erased-serde> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| errno | 0.3.15 | MIT OR Apache-2.0 | <https://github.com/lambda-fairy/rust-errno> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| event-listener | 5.4.2 | Apache-2.0 OR MIT | <https://github.com/smol-rs/event-listener> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| event-listener-strategy | 0.5.4 | Apache-2.0 OR MIT | <https://github.com/smol-rs/event-listener-strategy> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| fastrand | 2.5.0 | Apache-2.0 OR MIT | <https://github.com/smol-rs/fastrand> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 | <https://github.com/image-rs/fdeflate> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| field-offset | 0.3.6 | MIT OR Apache-2.0 | <https://github.com/Diggsey/rust-field-offset> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| find-msvc-tools | 0.1.15 | MIT OR Apache-2.0 | <https://github.com/rust-lang/cc-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | <https://github.com/rust-lang/flate2-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| fnv | 1.0.7 | Apache-2.0 / MIT | <https://github.com/servo/rust-fnv> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| foldhash | 0.2.0 | Zlib | <https://github.com/orlp/foldhash> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| foreign-types | 0.5.0 | MIT/Apache-2.0 | <https://github.com/sfackler/foreign-types> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| foreign-types-macros | 0.2.4 | MIT/Apache-2.0 | <https://github.com/sfackler/foreign-types> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| foreign-types-shared | 0.3.1 | MIT/Apache-2.0 | <https://github.com/sfackler/foreign-types> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 | <https://github.com/servo/rust-url> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| futures-channel | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| futures-core | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| futures-executor | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| futures-io | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| futures-lite | 2.6.1 | Apache-2.0 OR MIT | <https://github.com/smol-rs/futures-lite> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| futures-macro | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| futures-sink | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| futures-task | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| futures-util | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/futures-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gdk | 0.18.2 | MIT | <https://github.com/gtk-rs/gtk3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gdk-pixbuf | 0.18.5 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gdk-pixbuf-sys | 0.18.0 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gdk-sys | 0.18.2 | MIT | <https://github.com/gtk-rs/gtk3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gdkwayland-sys | 0.18.2 | MIT | <https://github.com/gtk-rs/gtk3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gdkx11 | 0.18.2 | MIT | <https://github.com/gtk-rs/gtk3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gdkx11-sys | 0.18.2 | MIT | <https://github.com/gtk-rs/gtk3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| generic-array | 0.14.7 | MIT | <https://github.com/fizyk20/generic-array> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| getrandom | 0.3.4 | MIT OR Apache-2.0 | <https://github.com/rust-random/getrandom> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| getrandom | 0.4.3 | MIT OR Apache-2.0 | <https://github.com/rust-random/getrandom> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gio | 0.18.4 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gio-sys | 0.18.1 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| glib | 0.18.5 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| glib-macros | 0.18.5 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| glib-sys | 0.18.1 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| glob | 0.3.4 | MIT OR Apache-2.0 | <https://github.com/rust-lang/glob> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gobject-sys | 0.18.0 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gtk | 0.18.2 | MIT | <https://github.com/gtk-rs/gtk3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gtk-sys | 0.18.2 | MIT | <https://github.com/gtk-rs/gtk3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| gtk3-macros | 0.18.2 | MIT | <https://github.com/gtk-rs/gtk3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| hashbrown | 0.12.3 | MIT OR Apache-2.0 | <https://github.com/rust-lang/hashbrown> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 | <https://github.com/rust-lang/hashbrown> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| heck | 0.4.1 | MIT OR Apache-2.0 | <https://github.com/withoutboats/heck> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| heck | 0.5.0 | MIT OR Apache-2.0 | <https://github.com/withoutboats/heck> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| hermit-abi | 0.5.3 | MIT OR Apache-2.0 | <https://github.com/hermit-os/hermit-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| hex | 0.4.3 | MIT OR Apache-2.0 | <https://github.com/KokaKiwi/rust-hex> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| hkdf | 0.13.0 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/KDFs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| hmac | 0.13.0 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/MACs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| html5ever | 0.39.0 | MIT OR Apache-2.0 | <https://github.com/servo/html5ever> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| html5ever | 0.40.1 | MIT OR Apache-2.0 | <https://github.com/servo/html5ever> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| http | 1.5.0 | MIT OR Apache-2.0 | <https://github.com/hyperium/http> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| http-body | 1.1.0 | MIT | <https://github.com/hyperium/http-body> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| http-body-util | 0.1.5 | MIT | <https://github.com/hyperium/http-body> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| httparse | 1.10.1 | MIT OR Apache-2.0 | <https://github.com/seanmonstar/httparse> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| hybrid-array | 0.4.15 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/hybrid-array> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| hyper | 1.13.0 | MIT | <https://github.com/hyperium/hyper> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| hyper-util | 0.1.21 | MIT | <https://github.com/hyperium/hyper-util> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| iana-time-zone | 0.1.65 | MIT OR Apache-2.0 | <https://github.com/strawlab/iana-time-zone> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| iana-time-zone-haiku | 0.1.2 | MIT OR Apache-2.0 | <https://github.com/strawlab/iana-time-zone> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| ico | 0.6.0 | MIT | <https://github.com/mdsteele/rust-ico> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| icu_collections | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| icu_locale_core | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| icu_normalizer | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| icu_normalizer_data | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| icu_properties | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| icu_properties_data | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| icu_provider | 2.4.0 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| ident_case | 1.0.1 | MIT/Apache-2.0 | <https://github.com/TedDriggs/ident_case> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| idna | 1.1.0 | MIT OR Apache-2.0 | <https://github.com/servo/rust-url> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT | <https://github.com/hsivonen/idna_adapter> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| indexmap | 1.9.3 | Apache-2.0 OR MIT | <https://github.com/bluss/indexmap> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| indexmap | 2.14.2 | Apache-2.0 OR MIT | <https://github.com/indexmap-rs/indexmap> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| infer | 0.22.0 | MIT | <https://github.com/bojand/infer> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| inout | 0.2.6 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/utils> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| ipnet | 2.12.2 | MIT OR Apache-2.0 | <https://github.com/krisprice/ipnet> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| is-docker | 0.2.0 | MIT | <https://github.com/TheLarkInn/is-docker> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| is-wsl | 0.4.0 | MIT | <https://github.com/TheLarkInn/is-wsl> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| itoa | 1.0.19 | MIT OR Apache-2.0 | <https://github.com/dtolnay/itoa> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| javascriptcore-rs | 1.1.2 | MIT | <https://github.com/tauri-apps/javascriptcore-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| javascriptcore-rs-sys | 1.1.1 | MIT | <https://github.com/tauri-apps/javascriptcore-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jiff | 0.2.46 | Unlicense OR MIT | <https://github.com/BurntSushi/jiff> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jiff | 1.0.3 | Unlicense OR MIT | <https://github.com/BurntSushi/jiff> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jiff-core | 0.1.8 | Unlicense OR MIT | <https://github.com/BurntSushi/jiff> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jiff-core | 1.0.2 | Unlicense OR MIT | <https://github.com/BurntSushi/jiff> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jiff-static | 0.2.46 | Unlicense OR MIT | <https://github.com/BurntSushi/jiff> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jiff-static | 1.0.3 | Unlicense OR MIT | <https://github.com/BurntSushi/jiff> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jiff-tzdb | 0.1.10 | Unlicense OR MIT | <https://github.com/BurntSushi/jiff> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jiff-tzdb | 1.0.0 | Unlicense OR MIT | <https://github.com/BurntSushi/jiff> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jiff-tzdb-platform | 0.1.3 | Unlicense OR MIT | <https://github.com/BurntSushi/jiff> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jiff-tzdb-platform | 1.0.0 | Unlicense OR MIT | <https://github.com/BurntSushi/jiff> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jni | 0.21.1 | MIT/Apache-2.0 | <https://github.com/jni-rs/jni-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jni-sys | 0.3.1 | MIT OR Apache-2.0 | <https://github.com/jni-rs/jni-sys> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jni-sys | 0.4.1 | MIT OR Apache-2.0 | <https://github.com/jni-rs/jni-sys> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jni-sys-macros | 0.4.1 | MIT OR Apache-2.0 | <https://github.com/jni-rs/jni-sys> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| js-sys | 0.3.107 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/js-sys> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| json-patch | 4.2.0 | MIT/Apache-2.0 | <https://github.com/idubrov/json-patch> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| jsonptr | 0.7.1 | MIT OR Apache-2.0 | <https://github.com/chanced/jsonptr> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| keyboard-types | 0.8.3 | MIT OR Apache-2.0 | <https://github.com/rust-windowing/keyboard-types> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| libappindicator | 0.9.0 | Apache-2.0 OR MIT | Unconfirmed (not declared in cached manifest) | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| libappindicator-sys | 0.9.0 | Apache-2.0 OR MIT | Unconfirmed (not declared in cached manifest) | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| libc | 0.2.191 | MIT OR Apache-2.0 | <https://github.com/rust-lang/libc> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| libdbus-sys | 0.2.7 | Apache-2.0/MIT | <https://github.com/diwic/dbus-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| libloading | 0.7.4 | ISC | <https://github.com/nagisa/rust_libloading> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| libredox | 0.1.25 | MIT | <https://gitlab.redox-os.org/redox-os/libredox> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| link-section | 0.19.4 | Apache-2.0 OR MIT | <https://github.com/mmastrac/linktime> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | <https://github.com/sunfishcode/linux-raw-sys> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| litemap | 0.8.3 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| lock_api | 0.4.14 | MIT OR Apache-2.0 | <https://github.com/Amanieu/parking_lot> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| log | 0.4.35 | MIT OR Apache-2.0 | <https://github.com/rust-lang/log> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| markup5ever | 0.39.0 | MIT OR Apache-2.0 | <https://github.com/servo/html5ever> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| markup5ever | 0.40.0 | MIT OR Apache-2.0 | <https://github.com/servo/html5ever> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| memchr | 2.8.3 | Unlicense OR MIT | <https://github.com/BurntSushi/memchr> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| memoffset | 0.9.1 | MIT | <https://github.com/Gilnaa/memoffset> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| mime | 0.3.18 | MIT OR Apache-2.0 | <https://github.com/hyperium/mime> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 | <https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | <https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| mio | 1.2.5 | MIT | <https://github.com/tokio-rs/mio> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| muda | 0.20.0 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/muda> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| ndk | 0.9.0 | MIT OR Apache-2.0 | <https://github.com/rust-mobile/ndk> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| ndk-context | 0.1.1 | MIT OR Apache-2.0 | <https://github.com/rust-windowing/android-ndk-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| ndk-sys | 0.6.0+11769913 | MIT OR Apache-2.0 | <https://github.com/rust-mobile/ndk> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| new_debug_unreachable | 1.0.6 | MIT | <https://github.com/mbrubeck/rust-debug-unreachable> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| num-conv | 0.2.2 | MIT OR Apache-2.0 | <https://github.com/jhpratt/num-conv> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | <https://github.com/rust-num/num-traits> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| num_enum | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 | <https://github.com/illicitonion/num_enum> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| num_enum_derive | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 | <https://github.com/illicitonion/num_enum> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2 | 0.6.5 | MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-app-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-cloud-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-core-data | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-core-foundation | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-core-graphics | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-core-image | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-core-location | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-core-text | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-encode | 4.1.0 | MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-exception-helper | 0.1.1 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-foundation | 0.3.2 | MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-io-surface | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-quartz-core | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-ui-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-user-notifications | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| objc2-web-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT | <https://github.com/madsmtm/objc2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| once_cell | 1.21.4 | MIT OR Apache-2.0 | <https://github.com/matklad/once_cell> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| open | 5.4.5 | MIT | <https://github.com/Byron/open-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| option-ext | 0.2.0 | MPL-2.0 | <https://github.com/soc/option-ext> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| ordered-stream | 0.2.0 | MIT OR Apache-2.0 | <https://github.com/danieldg/ordered-stream> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| pango | 0.18.3 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| pango-sys | 0.18.0 | MIT | <https://github.com/gtk-rs/gtk-rs-core> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| parking | 2.2.1 | Apache-2.0 OR MIT | <https://github.com/smol-rs/parking> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 | <https://github.com/Amanieu/parking_lot> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 | <https://github.com/Amanieu/parking_lot> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| password-hash | 0.5.0 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/traits/tree/master/password-hash> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 | <https://github.com/servo/rust-url> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| phf | 0.13.1 | MIT | <https://github.com/rust-phf/rust-phf> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| phf | 0.14.0 | MIT | <https://github.com/rust-phf/rust-phf> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| phf_codegen | 0.13.1 | MIT | <https://github.com/rust-phf/rust-phf> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| phf_codegen | 0.14.0 | MIT | <https://github.com/rust-phf/rust-phf> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| phf_generator | 0.13.1 | MIT | <https://github.com/rust-phf/rust-phf> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| phf_generator | 0.14.0 | MIT | <https://github.com/rust-phf/rust-phf> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| phf_macros | 0.13.1 | MIT | <https://github.com/rust-phf/rust-phf> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| phf_macros | 0.14.0 | MIT | <https://github.com/rust-phf/rust-phf> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| phf_shared | 0.13.1 | MIT | <https://github.com/rust-phf/rust-phf> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| phf_shared | 0.14.0 | MIT | <https://github.com/rust-phf/rust-phf> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| pin-project-lite | 0.2.18 | Apache-2.0 OR MIT | <https://github.com/taiki-e/pin-project-lite> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| piper | 0.2.5 | MIT OR Apache-2.0 | <https://github.com/smol-rs/piper> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 | <https://github.com/rust-lang/pkg-config-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| plist | 1.10.4 | MIT | <https://github.com/ebarnard/rust-plist> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| png | 0.18.1 | MIT OR Apache-2.0 | <https://github.com/image-rs/image-png> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| polling | 3.11.0 | Apache-2.0 OR MIT | <https://github.com/smol-rs/polling> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| poly1305 | 0.9.1 | Apache-2.0 OR MIT | <https://github.com/RustCrypto/universal-hashes> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| portable-atomic | 1.15.0 | Apache-2.0 OR MIT | <https://github.com/taiki-e/portable-atomic> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| portable-atomic-util | 0.2.8 | Apache-2.0 OR MIT | <https://github.com/taiki-e/portable-atomic-util> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| potential_utf | 0.1.6 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| powerfmt | 0.2.1 | MIT OR Apache-2.0 | <https://github.com/jhpratt/powerfmt> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| precomputed-hash | 0.1.1 | MIT | <https://github.com/emilio/precomputed-hash> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| privatevault | 1.0.0 | GPL-3.0-or-later | Local package; no upstream URL | Root Cargo.lock + local workspace manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| proc-macro-crate | 1.3.1 | MIT OR Apache-2.0 | <https://github.com/bkchr/proc-macro-crate> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| proc-macro-crate | 2.0.2 | MIT OR Apache-2.0 | <https://github.com/bkchr/proc-macro-crate> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| proc-macro-crate | 3.5.0 | MIT OR Apache-2.0 | <https://github.com/bkchr/proc-macro-crate> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| proc-macro-error | 1.0.4 | MIT OR Apache-2.0 | <https://gitlab.com/CreepySkeleton/proc-macro-error> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| proc-macro-error-attr | 1.0.4 | MIT OR Apache-2.0 | <https://gitlab.com/CreepySkeleton/proc-macro-error> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | <https://github.com/dtolnay/proc-macro2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| quick-xml | 0.41.0 | MIT | <https://github.com/tafia/quick-xml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| quick-xml | 0.42.0 | MIT | <https://github.com/tafia/quick-xml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| quote | 1.0.47 | MIT OR Apache-2.0 | <https://github.com/dtolnay/quote> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| r-efi | 5.3.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | <https://github.com/r-efi/r-efi> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| r-efi | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | <https://github.com/r-efi/r-efi> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| rand_core | 0.6.4 | MIT OR Apache-2.0 | <https://github.com/rust-random/rand> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib | <https://github.com/rust-windowing/raw-window-handle> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| redox_syscall | 0.5.18 | MIT | <https://gitlab.redox-os.org/redox-os/syscall> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| redox_users | 0.5.3 | MIT | <https://gitlab.redox-os.org/redox-os/users> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| ref-cast | 1.0.27 | MIT OR Apache-2.0 | <https://github.com/dtolnay/ref-cast> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| ref-cast-impl | 1.0.27 | MIT OR Apache-2.0 | <https://github.com/dtolnay/ref-cast> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| regex | 1.13.2 | MIT OR Apache-2.0 | <https://github.com/rust-lang/regex> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| regex-automata | 0.4.19 | MIT OR Apache-2.0 | <https://github.com/rust-lang/regex> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| regex-syntax | 0.8.12 | MIT OR Apache-2.0 | <https://github.com/rust-lang/regex> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| reqwest | 0.13.5 | MIT OR Apache-2.0 | <https://github.com/seanmonstar/reqwest> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| rfd | 0.17.2 | MIT | <https://github.com/PolyMeilex/rfd> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| rustc-hash | 2.1.3 | Apache-2.0 OR MIT | <https://github.com/rust-lang/rustc-hash> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| rustc_version | 0.4.1 | MIT OR Apache-2.0 | <https://github.com/djc/rustc-version-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | <https://github.com/bytecodealliance/rustix> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| rustversion | 1.0.23 | MIT OR Apache-2.0 | <https://github.com/dtolnay/rustversion> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| same-file | 1.0.6 | Unlicense/MIT | <https://github.com/BurntSushi/same-file> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| schemars | 0.8.22 | MIT | <https://github.com/GREsau/schemars> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| schemars | 0.9.0 | MIT | <https://github.com/GREsau/schemars> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| schemars | 1.2.3 | MIT | <https://github.com/GREsau/schemars> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| schemars_derive | 0.8.22 | MIT | <https://github.com/GREsau/schemars> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 | <https://github.com/bluss/scopeguard> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| secrecy | 0.10.3 | Apache-2.0 OR MIT | <https://github.com/iqlusioninc/crates/tree/main/secrecy> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| selectors | 0.38.0 | MPL-2.0 | <https://github.com/servo/stylo> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| selectors | 0.41.0 | MPL-2.0 | <https://github.com/servo/stylo> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| semver | 1.0.28 | MIT OR Apache-2.0 | <https://github.com/dtolnay/semver> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serde | 1.0.229 | MIT OR Apache-2.0 | <https://github.com/serde-rs/serde> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serde-untagged | 0.1.9 | MIT OR Apache-2.0 | <https://github.com/dtolnay/serde-untagged> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serde_core | 1.0.229 | MIT OR Apache-2.0 | <https://github.com/serde-rs/serde> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 | <https://github.com/serde-rs/serde> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serde_derive_internals | 0.29.1 | MIT OR Apache-2.0 | <https://github.com/serde-rs/serde> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serde_json | 1.0.154 | MIT OR Apache-2.0 | <https://github.com/serde-rs/json> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serde_repr | 0.1.21 | MIT OR Apache-2.0 | <https://github.com/dtolnay/serde-repr> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serde_spanned | 0.6.9 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serde_spanned | 1.1.3 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serde_with | 3.25.0 | MIT OR Apache-2.0 | <https://github.com/jonasbb/serde_with> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serde_with_macros | 3.25.0 | MIT OR Apache-2.0 | <https://github.com/jonasbb/serde_with> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serialize-to-javascript | 0.1.2 | MIT OR Apache-2.0 | <https://github.com/chippers/serialize-to-javascript> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| serialize-to-javascript-impl | 0.1.2 | MIT OR Apache-2.0 | <https://github.com/chippers/serialize-to-javascript> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| servo_arc | 0.4.3 | MIT OR Apache-2.0 | <https://github.com/servo/stylo> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| servo_arc | 0.5.0 | MIT OR Apache-2.0 | <https://github.com/servo/stylo> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| sha2 | 0.10.9 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/hashes> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| sha2 | 0.11.2 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/hashes> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| shlex | 2.0.1 | MIT OR Apache-2.0 | <https://github.com/comex/rust-shlex> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| signal-hook-registry | 1.4.8 | MIT OR Apache-2.0 | <https://github.com/vorner/signal-hook> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| simd-adler32 | 0.3.10 | MIT | <https://github.com/mcountryman/simd-adler32> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| siphasher | 1.0.4 | MIT OR Apache-2.0 | <https://github.com/jedisct1/rust-siphash> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| slab | 0.4.12 | MIT | <https://github.com/tokio-rs/slab> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| smallvec | 1.16.6 | MIT OR Apache-2.0 | <https://github.com/smallvec/smallvec> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| socket2 | 0.6.5 | MIT OR Apache-2.0 | <https://github.com/rust-lang/socket2> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| softbuffer | 0.4.8 | MIT OR Apache-2.0 | <https://github.com/rust-windowing/softbuffer> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| soup3 | 0.5.0 | MIT | <https://gitlab.gnome.org/World/Rust/soup3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| soup3-sys | 0.5.0 | MIT | <https://gitlab.gnome.org/World/Rust/soup3-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 | <https://github.com/storyyeller/stable_deref_trait> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| static_vcruntime | 3.0.0 | MIT OR Apache-2.0 OR Zlib | <https://github.com/ChrisDenton/static_vcruntime> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| string_cache | 0.11.0 | MIT OR Apache-2.0 | <https://github.com/servo/string-cache> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| string_cache | 0.9.0 | MIT OR Apache-2.0 | <https://github.com/servo/string-cache> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| string_cache_codegen | 0.11.2 | MIT OR Apache-2.0 | <https://github.com/servo/string-cache> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| string_cache_codegen | 0.6.1 | MIT OR Apache-2.0 | <https://github.com/servo/string-cache> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| strsim | 0.11.1 | MIT | <https://github.com/rapidfuzz/strsim-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| subtle | 2.6.1 | BSD-3-Clause | <https://github.com/dalek-cryptography/subtle> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| swift-rs | 1.0.9 | MIT OR Apache-2.0 | <https://github.com/Brendonovich/swift-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| syn | 1.0.109 | MIT OR Apache-2.0 | <https://github.com/dtolnay/syn> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| syn | 2.0.119 | MIT OR Apache-2.0 | <https://github.com/dtolnay/syn> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| syn | 3.0.10 | MIT OR Apache-2.0 | <https://github.com/dtolnay/syn> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| sync_wrapper | 1.0.2 | Apache-2.0 | <https://github.com/Actyx/sync_wrapper> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| synstructure | 0.14.0 | MIT | <https://github.com/mystor/synstructure> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| system-deps | 6.2.2 | MIT OR Apache-2.0 | <https://github.com/gdesmott/system-deps> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tao | 0.37.3 | Apache-2.0 | <https://github.com/tauri-apps/tao> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tao-macros | 0.1.4 | MIT OR Apache-2.0 | <https://github.com/tauri-apps/tao> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| target-lexicon | 0.12.16 | Apache-2.0 WITH LLVM-exception | <https://github.com/bytecodealliance/target-lexicon> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri | 2.12.7 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-build | 2.7.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-codegen | 2.7.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-macros | 2.7.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-plugin | 2.7.4 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-plugin-dialog | 2.8.4 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/plugins-workspace> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-plugin-fs | 2.7.1 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/plugins-workspace> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-plugin-opener | 2.7.3 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/plugins-workspace> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-plugin-single-instance | 2.5.5 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/plugins-workspace> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-runtime | 2.12.4 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-runtime-wry | 2.12.5 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-utils | 2.10.4 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tauri-winres | 0.3.7 | MIT | <https://github.com/tauri-apps/winres> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tempfile | 3.27.0 | MIT OR Apache-2.0 | <https://github.com/Stebalien/tempfile> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tendril | 0.5.1 | MIT OR Apache-2.0 | <https://github.com/servo/html5ever> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| thiserror | 1.0.69 | MIT OR Apache-2.0 | <https://github.com/dtolnay/thiserror> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | <https://github.com/dtolnay/thiserror> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| thiserror-impl | 1.0.69 | MIT OR Apache-2.0 | <https://github.com/dtolnay/thiserror> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 | <https://github.com/dtolnay/thiserror> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| time | 0.3.55 | MIT OR Apache-2.0 | <https://github.com/time-rs/time> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| time-core | 0.1.9 | MIT OR Apache-2.0 | <https://github.com/time-rs/time> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| time-macros | 0.2.32 | MIT OR Apache-2.0 | <https://github.com/time-rs/time> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tinystr | 0.8.5 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tinyvec | 1.13.3 | Zlib OR Apache-2.0 OR MIT | <https://github.com/Lokathor/tinyvec> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tokio | 1.54.1 | MIT | <https://github.com/tokio-rs/tokio> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tokio-util | 0.7.20 | MIT | <https://github.com/tokio-rs/tokio> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| toml | 0.8.2 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| toml | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| toml_datetime | 0.6.3 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| toml_datetime | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| toml_edit | 0.19.15 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| toml_edit | 0.20.2 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| toml_edit | 0.25.21+spec-1.1.0 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| toml_parser | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| toml_writer | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 | <https://github.com/toml-rs/toml> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tower | 0.5.3 | MIT | <https://github.com/tower-rs/tower> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tower-http | 0.6.11 | MIT | <https://github.com/tower-rs/tower-http> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tower-layer | 0.3.3 | MIT | <https://github.com/tower-rs/tower> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tower-service | 0.3.3 | MIT | <https://github.com/tower-rs/tower> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tracing | 0.1.44 | MIT | <https://github.com/tokio-rs/tracing> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tracing-attributes | 0.1.31 | MIT | <https://github.com/tokio-rs/tracing> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tracing-core | 0.1.36 | MIT | <https://github.com/tokio-rs/tracing> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| tray-icon | 0.25.1 | MIT OR Apache-2.0 | <https://github.com/tauri-apps/tray-icon> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| try-lock | 0.2.5 | MIT | <https://github.com/seanmonstar/try-lock> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| typeid | 1.0.3 | MIT OR Apache-2.0 | <https://github.com/dtolnay/typeid> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| typenum | 1.20.1 | MIT OR Apache-2.0 | <https://github.com/paholg/typenum> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| uds_windows | 1.2.1 | MIT | <https://github.com/haraldh/rust_uds_windows> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | <https://github.com/dtolnay/unicode-ident> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| unicode-normalization | 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 | <https://github.com/unicode-rs/unicode-normalization> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| unicode-segmentation | 1.13.3 | MIT OR Apache-2.0 | <https://github.com/unicode-rs/unicode-segmentation> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| universal-hash | 0.6.1 | MIT OR Apache-2.0 | <https://github.com/RustCrypto/traits> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| url | 2.5.9 | MIT OR Apache-2.0 | <https://github.com/servo/rust-url> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| urlpattern | 0.6.0 | MIT | <https://github.com/denoland/rust-urlpattern> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT | <https://github.com/hsivonen/utf8_iter> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| utf_types | 1.0.0 | Apache-2.0 OR MIT | <https://github.com/hsivonen/utf_types> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| uuid | 1.29.3 | Apache-2.0 OR MIT | <https://github.com/uuid-rs/uuid> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| vault-bench | 1.0.0 | GPL-3.0-or-later | Local package; no upstream URL | Root Cargo.lock + local workspace manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| vault-core | 1.0.0 | GPL-3.0-or-later | Local package; no upstream URL | Root Cargo.lock + local workspace manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| vault-crypto | 1.0.0 | GPL-3.0-or-later | Local package; no upstream URL | Root Cargo.lock + local workspace manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| vault-engine | 1.0.0 | GPL-3.0-or-later | Local package; no upstream URL | Root Cargo.lock + local workspace manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| vault-format | 1.0.0 | GPL-3.0-or-later | Local package; no upstream URL | Root Cargo.lock + local workspace manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| vault-io | 1.0.0 | GPL-3.0-or-later | Local package; no upstream URL | Root Cargo.lock + local workspace manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| vault-security | 1.0.0 | GPL-3.0-or-later | Local package; no upstream URL | Root Cargo.lock + local workspace manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| vault-testkit | 1.0.0 | GPL-3.0-or-later | Local package; no upstream URL | Root Cargo.lock + local workspace manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| version-compare | 0.2.1 | MIT | <https://gitlab.com/timvisee/version-compare> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| version_check | 0.9.5 | MIT/Apache-2.0 | <https://github.com/SergioBenitez/version_check> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| vswhom | 0.1.0 | MIT | <https://github.com/nabijaczleweli/vswhom.rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| vswhom-sys | 0.1.3 | MIT | <https://github.com/nabijaczleweli/vswhom-sys.rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| walkdir | 2.5.1 | Unlicense/MIT | <https://github.com/BurntSushi/walkdir> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| want | 0.3.2 | MIT | <https://github.com/seanmonstar/want> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| wasi | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | <https://github.com/bytecodealliance/wasi> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| wasip2 | 1.0.4+wasi-0.2.12 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | <https://github.com/bytecodealliance/wasi-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| wasm-bindgen | 0.2.130 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| wasm-bindgen-futures | 0.4.80 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/futures> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| wasm-bindgen-macro | 0.2.130 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/macro> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| wasm-bindgen-macro-support | 0.2.130 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/main/crates/macro-support> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| wasm-bindgen-shared | 0.2.130 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/shared> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| wasm-streams | 0.5.0 | MIT OR Apache-2.0 | <https://github.com/MattiasBuelens/wasm-streams> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| web-sys | 0.3.107 | MIT OR Apache-2.0 | <https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/web-sys> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| web-time | 1.1.0 | MIT OR Apache-2.0 | <https://github.com/daxpedda/web-time> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| web_atoms | 0.2.6 | MIT OR Apache-2.0 | <https://github.com/servo/html5ever> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| web_atoms | 0.3.0 | MIT OR Apache-2.0 | <https://github.com/servo/html5ever> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| webkit2gtk | 2.0.2 | MIT | <https://github.com/tauri-apps/webkit2gtk-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| webkit2gtk-sys | 2.0.2 | MIT | <https://github.com/tauri-apps/webkit2gtk-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| webview2-com | 0.39.1 | MIT | <https://github.com/wravery/webview2-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| webview2-com-macros | 0.8.1 | MIT | <https://github.com/wravery/webview2-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| webview2-com-sys | 0.39.1 | MIT | <https://github.com/wravery/webview2-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| winapi | 0.3.9 | MIT/Apache-2.0 | <https://github.com/retep998/winapi-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| winapi-i686-pc-windows-gnu | 0.4.0 | MIT/Apache-2.0 | <https://github.com/retep998/winapi-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| winapi-util | 0.1.11 | Unlicense OR MIT | <https://github.com/BurntSushi/winapi-util> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| winapi-x86_64-pc-windows-gnu | 0.4.0 | MIT/Apache-2.0 | <https://github.com/retep998/winapi-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| window-vibrancy | 0.8.1 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri-plugin-vibrancy> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows | 0.62.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-collections | 0.3.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-core | 0.62.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-future | 0.3.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-implement | 0.60.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-interface | 0.59.3 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-numerics | 0.3.1 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-result | 0.4.1 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-strings | 0.5.1 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-sys | 0.45.0 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-targets | 0.42.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-threading | 0.2.1 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows-version | 0.1.7 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows_aarch64_gnullvm | 0.42.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows_aarch64_msvc | 0.42.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows_i686_gnu | 0.42.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows_i686_msvc | 0.42.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows_x86_64_gnu | 0.42.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows_x86_64_gnullvm | 0.42.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| windows_x86_64_msvc | 0.42.2 | MIT OR Apache-2.0 | <https://github.com/microsoft/windows-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| winnow | 0.5.40 | MIT | <https://github.com/winnow-rs/winnow> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| winnow | 1.0.5 | MIT | <https://github.com/winnow-rs/winnow> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| winreg | 0.56.0 | MIT | <https://github.com/gentoo90/winreg-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| wit-bindgen | 0.57.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | <https://github.com/bytecodealliance/wit-bindgen> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| writeable | 0.6.4 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| wry | 0.57.4 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/wry> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| x11 | 2.21.0 | MIT | <https://github.com/AltF02/x11-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| x11-dl | 2.21.0 | MIT | <https://github.com/AltF02/x11-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| yoke | 0.8.4 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| yoke-derive | 0.8.4 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zbus | 5.19.0 | MIT | <https://github.com/z-galaxy/zbus> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zbus_macros | 5.19.0 | MIT | <https://github.com/z-galaxy/zbus> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zbus_names | 4.3.5 | MIT | <https://github.com/z-galaxy/zbus> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zcheapstr | 1.4.0 | MIT | <https://github.com/z-galaxy/zcheapstr> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zerofrom | 0.1.8 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zerofrom-derive | 0.1.8 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zeroize | 1.9.2 | Apache-2.0 OR MIT | <https://github.com/RustCrypto/utils> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zerotrie | 0.2.5 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zerovec | 0.11.9 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zerovec-derive | 0.11.7 | Unicode-3.0 | <https://github.com/unicode-org/icu4x> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zlib-rs | 0.6.9 | Zlib | <https://github.com/trifectatechfoundation/zlib-rs> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zmij | 1.0.23 | MIT | <https://github.com/dtolnay/zmij> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zvariant | 5.15.1 | MIT | <https://github.com/z-galaxy/zbus> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zvariant_derive | 5.15.1 | MIT | <https://github.com/z-galaxy/zbus> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |
| zvariant_utils | 4.2.0 | MIT | <https://github.com/z-galaxy/zbus> | Root Cargo.lock + cached crates.io manifest | Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result |

## pnpm (desktop lockfile)

| Package | Exact version | Lock selector | Declared license | Upstream repository | Evidence | Advisory/audit coverage |
|---|---|---|---|---|---|---|
| @babel/helper-string-parser | 7.29.15 | 7.29.15 | MIT | <https://github.com/babel/babel> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @babel/helper-string-parser | 8.1.3 | 8.1.3 | MIT | <https://github.com/babel/babel> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @babel/helper-validator-identifier | 7.29.7 | 7.29.7 | MIT | <https://github.com/babel/babel> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @babel/helper-validator-identifier | 8.0.6 | 8.0.6 | MIT | <https://github.com/babel/babel> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @babel/parser | 7.29.15 | 7.29.15 | MIT | <https://github.com/babel/babel> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @babel/parser | 8.1.3 | 8.1.3 | MIT | <https://github.com/babel/babel> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @babel/types | 7.29.15 | 7.29.15 | MIT | <https://github.com/babel/babel> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @babel/types | 8.1.3 | 8.1.3 | MIT | <https://github.com/babel/babel> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @emnapi/core | 2.0.0-beta.2 | 2.0.0-beta.2 | MIT | <https://github.com/toyobayashi/emnapi> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @emnapi/runtime | 2.0.0-beta.2 | 2.0.0-beta.2 | MIT | <https://github.com/toyobayashi/emnapi> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @emnapi/wasi-threads | 2.2.0 | 2.2.0 | MIT | <https://github.com/toyobayashi/emnapi> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @intlify/core-base | 11.4.23 | 11.4.23 | MIT | <https://github.com/intlify/vue-i18n> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @intlify/devtools-types | 11.4.23 | 11.4.23 | MIT | <https://github.com/intlify/vue-i18n> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @intlify/message-compiler | 11.4.23 | 11.4.23 | MIT | <https://github.com/intlify/vue-i18n> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @intlify/shared | 11.4.23 | 11.4.23 | MIT | <https://github.com/intlify/vue-i18n> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @jridgewell/gen-mapping | 0.3.5 | 0.3.5 | MIT | <https://github.com/jridgewell/gen-mapping> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @jridgewell/remapping | 2.3.5 | 2.3.5 | MIT | <https://github.com/jridgewell/sourcemaps> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @jridgewell/resolve-uri | 3.1.3 | 3.1.3 | MIT | <https://github.com/jridgewell/resolve-uri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @jridgewell/set-array | 1.2.1 | 1.2.1 | MIT | <https://github.com/jridgewell/set-array> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @jridgewell/sourcemap-codec | 1.6.0 | 1.6.0 | MIT | <https://github.com/jridgewell/sourcemaps> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @jridgewell/trace-mapping | 0.3.31 | 0.3.31 | MIT | <https://github.com/jridgewell/sourcemaps> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @lucide/vue | 1.80.0 | 1.80.0 | ISC | <https://github.com/lucide-icons/lucide> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @napi-rs/wasm-runtime | 1.2.6 | 1.2.6 | MIT | <https://github.com/napi-rs/napi-rs> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @oxc-project/types | 0.156.0 | 0.156.0 | MIT | <https://github.com/oxc-project/oxc> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-android-arm-eabi | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-android-arm64 | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-darwin-arm64 | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-darwin-x64 | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-freebsd-x64 | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-linux-arm-gnueabihf | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-linux-arm64-gnu | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-linux-arm64-musl | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-linux-ppc64-gnu | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-linux-s390x-gnu | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-linux-x64-gnu | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-linux-x64-musl | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-openharmony-arm64 | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-wasm32-wasi | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-win32-arm64-msvc | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/binding-win32-x64-msvc | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @rolldown/pluginutils | 1.1.1 | 1.1.1 | MIT | <https://github.com/rolldown/plugins> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/node | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-android-arm64 | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-darwin-arm64 | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-darwin-x64 | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-freebsd-x64 | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-linux-arm-gnueabihf | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-linux-arm64-gnu | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-linux-arm64-musl | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-linux-x64-gnu | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-linux-x64-musl | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-wasm32-wasi | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-win32-arm64-msvc | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/oxide-win32-x64-msvc | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tailwindcss/vite | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/api | 2.12.5 | 2.12.5 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli-darwin-arm64 | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli-darwin-x64 | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli-linux-arm-gnueabihf | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli-linux-arm64-gnu | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli-linux-arm64-musl | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli-linux-riscv64-gnu | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli-linux-x64-gnu | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli-linux-x64-musl | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli-win32-arm64-msvc | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli-win32-ia32-msvc | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/cli-win32-x64-msvc | 2.12.6 | 2.12.6 | Apache-2.0 OR MIT | <https://github.com/tauri-apps/tauri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tauri-apps/plugin-opener | 2.7.3 | 2.7.3 | MIT OR Apache-2.0 | <https://github.com/tauri-apps/plugins-workspace> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @tybys/wasm-util | 0.10.5 | 0.10.5 | MIT | <https://github.com/toyobayashi/wasm-util> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @types/estree | 1.0.11 | 1.0.11 | MIT | <https://github.com/DefinitelyTyped/DefinitelyTyped> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @types/localforage | 0.0.34 | 0.0.34 | MIT | <https://github.com/DefinitelyTyped/DefinitelyTyped> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| @vitejs/plugin-vue | 6.0.11 | 6.0.11 | MIT | <https://github.com/vitejs/vite-plugin-vue> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @volar/language-core | 2.4.30 | 2.4.30 | MIT | <https://github.com/volarjs/volar.js> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @volar/language-service | 2.4.30 | 2.4.30 | MIT | <https://github.com/volarjs/volar.js> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @volar/source-map | 2.4.30 | 2.4.30 | MIT | <https://github.com/volarjs/volar.js> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @volar/typescript | 2.4.30 | 2.4.30 | MIT | <https://github.com/volarjs/volar.js> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue-macros/common | 3.1.4 | 3.1.4 | MIT | <https://github.com/vue-macros/vue-macros> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/compiler-core | 3.5.46 | 3.5.46 | MIT | <https://github.com/vuejs/core> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/compiler-dom | 3.5.46 | 3.5.46 | MIT | <https://github.com/vuejs/core> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/compiler-sfc | 3.5.46 | 3.5.46 | MIT | <https://github.com/vuejs/core> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/compiler-ssr | 3.5.46 | 3.5.46 | MIT | <https://github.com/vuejs/core> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/devtools-api | 6.5.0 | 6.5.0 | MIT | <https://github.com/vuejs/vue-devtools> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/devtools-api | 8.2.1 | 8.2.1 | MIT | <https://github.com/vuejs/devtools> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/devtools-kit | 8.2.1 | 8.2.1 | MIT | <https://github.com/vuejs/devtools> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/devtools-shared | 8.2.1 | 8.2.1 | MIT | <https://github.com/vuejs/devtools> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/language-core | 3.3.14 | 3.3.14 | MIT | <https://github.com/vuejs/language-tools> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/reactivity | 3.5.46 | 3.5.46 | MIT | <https://github.com/vuejs/core> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/runtime-core | 3.5.46 | 3.5.46 | MIT | <https://github.com/vuejs/core> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/runtime-dom | 3.5.46 | 3.5.46 | MIT | <https://github.com/vuejs/core> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/server-renderer | 3.5.46 | 3.5.46 | MIT | <https://github.com/vuejs/core> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @vue/shared | 3.5.46 | 3.5.46 | MIT | <https://github.com/vuejs/core> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| @xmldom/xmldom | 0.7.5 | 0.7.5 | MIT | <https://github.com/xmldom/xmldom> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| acorn | 8.19.0 | 8.19.0 | MIT | <https://github.com/acornjs/acorn> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| alien-signals | 3.2.1 | 3.2.1 | MIT | <https://github.com/stackblitz/alien-signals> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| ast-kit | 2.1.2 | 2.1.2 | MIT | <https://github.com/sxzz/ast-kit> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| ast-kit | 3.0.1 | 3.0.1 | MIT | <https://github.com/sxzz/ast-kit> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| ast-walker-scope | 0.10.0 | 0.10.0 | MIT | <https://github.com/sxzz/ast-walker-scope> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| birpc | 2.6.1 | 2.6.1 | MIT | <https://github.com/antfu-collective/birpc> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| chokidar | 6.0.0 | 6.0.0 | MIT | <https://github.com/paulmillr/chokidar> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| confbox | 0.1.8 | 0.1.8 | MIT | <https://github.com/unjs/confbox> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| confbox | 0.3.2 | 0.3.2 | MIT | unjs/confbox | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| core-js | 3.51.0 | 3.51.0 | MIT | <https://github.com/zloirock/core-js> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| core-util-is | 1.0.3 | 1.0.3 | MIT | <https://github.com/isaacs/core-util-is> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| csstype | 3.2.4 | 3.2.4 | MIT | <https://github.com/frenic/csstype> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| d | 1.0.2 | 1.0.2 | ISC | <https://github.com/medikoo/d> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| detect-libc | 2.1.2 | 2.1.2 | Apache-2.0 | <https://github.com/lovell/detect-libc> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| enhanced-resolve | 5.27.0 | 5.27.0 | MIT | <https://github.com/webpack/enhanced-resolve> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| entities | 7.0.1 | 7.0.1 | BSD-2-Clause | <https://github.com/fb55/entities> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| epubjs | 0.3.93 | 0.3.93 | BSD-2-Clause | <https://github.com/futurepress/epub.js> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| es5-ext | 0.10.64 | 0.10.64 | ISC | <https://github.com/medikoo/es5-ext> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| es6-iterator | 2.0.3 | 2.0.3 | MIT | <https://github.com/medikoo/es6-iterator> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| es6-symbol | 3.1.4 | 3.1.4 | ISC | <https://github.com/medikoo/es6-symbol> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| esniff | 2.0.1 | 2.0.1 | ISC | <https://github.com/medikoo/esniff> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| estree-walker | 2.0.2 | 2.0.2 | MIT | <https://github.com/Rich-Harris/estree-walker> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| estree-walker | 3.0.3 | 3.0.3 | MIT | <https://github.com/Rich-Harris/estree-walker> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| event-emitter | 0.3.7 | 0.3.7 | ISC | <https://github.com/medikoo/event-emitter> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| exsolve | 1.2.0 | 1.2.0 | MIT | unjs/exsolve | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| ext | 1.7.0 | 1.7.0 | ISC | <https://github.com/medikoo/es5-ext#ext> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| fdir | 6.5.0 | 6.5.0 | MIT | <https://github.com/thecodrr/fdir> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| fsevents | 2.3.3 | 2.3.3 | MIT | <https://github.com/fsevents/fsevents> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| graceful-fs | 4.2.12 | 4.2.12 | BlueOak-1.0.0 | <https://github.com/isaacs/node-graceful-fs> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| hookable | 5.5.3 | 5.5.3 | MIT | <https://github.com/unjs/hookable> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| immediate | 3.0.6 | 3.0.6 | MIT | <https://github.com/calvinmetcalf/immediate> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| inherits | 2.0.4 | 2.0.4 | ISC | <https://github.com/isaacs/inherits> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| isarray | 1.0.0 | 1.0.0 | MIT | <https://github.com/juliangruber/isarray> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| jiti | 2.7.0 | 2.7.0 | MIT | <https://github.com/unjs/jiti> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| jszip | 3.10.2 | 3.10.2 | MIT OR GPL-3.0-or-later | <https://github.com/Stuk/jszip> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| lie | 3.1.1 | 3.1.1 | MIT | <https://github.com/calvinmetcalf/lie> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| lie | 3.3.0 | 3.3.0 | MIT | <https://github.com/calvinmetcalf/lie> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| lightningcss | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| lightningcss-android-arm64 | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| lightningcss-darwin-arm64 | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| lightningcss-darwin-x64 | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| lightningcss-freebsd-x64 | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| lightningcss-linux-arm-gnueabihf | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| lightningcss-linux-arm64-gnu | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| lightningcss-linux-arm64-musl | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| lightningcss-linux-x64-gnu | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| lightningcss-linux-x64-musl | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| lightningcss-win32-arm64-msvc | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| lightningcss-win32-x64-msvc | 1.33.0 | 1.33.0 | MPL-2.0 | <https://github.com/parcel-bundler/lightningcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| local-pkg | 1.2.1 | 1.2.1 | MIT | <https://github.com/antfu-collective/local-pkg> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| local-pkg | 2.0.0 | 2.0.0 | MIT | <https://github.com/antfu-collective/local-pkg> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| localforage | 1.10.0 | 1.10.0 | Apache-2.0 | <https://github.com/localForage/localForage> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| lodash | 4.18.1 | 4.18.1 | MIT | <https://github.com/lodash/lodash> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| magic-string | 0.30.21 | 0.30.21 | MIT | <https://github.com/Rich-Harris/magic-string> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| magic-string | 1.4.5 | 1.4.5 | MIT | <https://github.com/Rich-Harris/magic-string> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| magic-string-ast | 1.0.2 | 1.0.2 | MIT | <https://github.com/sxzz/magic-string-ast> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| marks-pane | 1.0.9 | 1.0.9 | MIT | <https://github.com/fchasen/marks> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| mlly | 1.8.2 | 1.8.2 | MIT | <https://github.com/unjs/mlly> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| muggle-string | 0.4.1 | 0.4.1 | MIT | <https://github.com/johnsoncodehk/muggle-string> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| nanoid | 3.3.20 | 3.3.20 | MIT | <https://github.com/ai/nanoid> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| next-tick | 1.1.0 | 1.1.0 | ISC | <https://github.com/medikoo/next-tick> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| nostics | 1.4.0 | 1.4.0 | MIT | <https://github.com/vercel-labs/nostics> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| pako | 1.0.2 | 1.0.2 | MIT | <https://github.com/nodeca/pako> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| path-browserify | 1.0.1 | 1.0.1 | MIT | <https://github.com/browserify/path-browserify> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| path-webpack | 0.0.3 | 0.0.3 | MIT | <https://github.com/fchasen/path-webpack> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| pathe | 2.0.3 | 2.0.3 | MIT | <https://github.com/unjs/pathe> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| perfect-debounce | 2.1.0 | 2.1.0 | MIT | <https://github.com/unjs/perfect-debounce> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| picocolors | 1.1.1 | 1.1.1 | ISC | <https://github.com/alexeyraspopov/picocolors> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| picomatch | 4.0.7 | 4.0.7 | MIT | <https://github.com/micromatch/picomatch> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| pinia | 4.1.0 | 4.1.0 | MIT | <https://github.com/vuejs/pinia> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| pkg-types | 1.3.1 | 1.3.1 | MIT | <https://github.com/unjs/pkg-types> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| pkg-types | 2.4.0 | 2.4.0 | MIT | unjs/pkg-types | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| postcss | 8.5.33 | 8.5.33 | MIT | <https://github.com/postcss/postcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| process-nextick-args | 2.0.1 | 2.0.1 | MIT | <https://github.com/calvinmetcalf/process-nextick-args> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| quansync | 0.2.11 | 0.2.11 | MIT | <https://github.com/quansync-dev/quansync> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| quansync | 1.0.0 | 1.0.0 | MIT | <https://github.com/quansync-dev/quansync> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| readable-stream | 2.3.6 | 2.3.6 | MIT | <https://github.com/nodejs/readable-stream> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| readdirp | 5.1.1 | 5.1.1 | MIT | <https://github.com/paulmillr/readdirp> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| rolldown | 1.2.19 | 1.2.19 | MIT | <https://github.com/rolldown/rolldown> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| safe-buffer | 5.1.2 | 5.1.2 | MIT | <https://github.com/feross/safe-buffer> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| scule | 1.3.0 | 1.3.0 | MIT | <https://github.com/unjs/scule> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| setimmediate | 1.0.5 | 1.0.5 | MIT | <https://github.com/yuzujs/setImmediate> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| source-map-js | 1.2.4 | 1.2.4 | BSD-3-Clause | <https://github.com/7rulnik/source-map-js> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| string_decoder | 1.1.1 | 1.1.1 | MIT | <https://github.com/nodejs/string_decoder> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| tailwindcss | 4.3.5 | 4.3.5 | MIT | <https://github.com/tailwindlabs/tailwindcss> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| tapable | 2.3.4 | 2.3.4 | MIT | ssh://git@github.com/webpack/tapable | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| tinyglobby | 0.2.17 | 0.2.17 | MIT | <https://github.com/SuperchupuDev/tinyglobby> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| tslib | 2.9.1 | 2.9.1 | 0BSD | <https://github.com/Microsoft/tslib> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| type | 2.7.3 | 2.7.3 | ISC | <https://github.com/medikoo/type> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| typescript | 6.0.3 | 6.0.3 | Apache-2.0 | <https://github.com/microsoft/TypeScript> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| ufo | 1.6.4 | 1.6.4 | MIT | <https://github.com/unjs/ufo> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| unplugin | 3.7.0 | 3.7.0 | MIT | <https://github.com/unjs/unplugin> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| unplugin-utils | 0.3.2 | 0.3.2 | MIT | <https://github.com/sxzz/unplugin-utils> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| util-deprecate | 1.0.2 | 1.0.2 | MIT | <https://github.com/TooTallNate/util-deprecate> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed: post-P6 dependency; configured audit endpoint unavailable |
| vite | 8.3.8 | 8.3.8 | MIT | <https://github.com/vitejs/vite> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| vscode-jsonrpc | 10.0.1 | 10.0.1 | MIT | <https://github.com/Microsoft/vscode-languageserver-node> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| vscode-languageserver-protocol | 3.18.6 | 3.18.6 | MIT | <https://github.com/Microsoft/vscode-languageserver-node> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| vscode-languageserver-textdocument | 1.0.16 | 1.0.16 | MIT | <https://github.com/Microsoft/vscode-languageserver-node> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| vscode-languageserver-types | 3.18.6 | 3.18.6 | MIT | <https://github.com/Microsoft/vscode-languageserver-node> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| vscode-uri | 3.2.0 | 3.2.0 | MIT | <https://github.com/microsoft/vscode-uri> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| vue | 3.5.46 | 3.5.46 | MIT | <https://github.com/vuejs/core> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| vue-i18n | 11.4.23 | 11.4.23 | MIT | <https://github.com/intlify/vue-i18n> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| vue-router | 5.5.1 | 5.5.1 | MIT | <https://github.com/vuejs/router> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| vue-tsc | 3.3.14 | 3.3.14 | MIT | <https://github.com/vuejs/language-tools> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
| webpack-virtual-modules | 0.6.2 | 0.6.2 | MIT | <https://github.com/sysgears/webpack-virtual-modules> | pnpm-lock.yaml + official npm registry metadata | Unconfirmed generally; pnpm audit reported 0 for lock snapshot |
