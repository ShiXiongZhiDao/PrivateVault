#!/usr/bin/env python3
"""Generate docs/DEPENDENCIES.md from the checked-in lockfiles.

Requires Python 3.11+ (stdlib only) and an existing populated Cargo cache.
npm license/repository fields are fetched from the official registry; failures
are written as unconfirmed rather than guessed. No project files are modified
except the requested inventory document.
"""

from __future__ import annotations

import argparse
import ast
import concurrent.futures
import datetime as dt
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tomllib
import urllib.parse
import urllib.request

ROOT = Path(__file__).resolve().parents[2]


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def cell(value: object) -> str:
    text = str(value).replace("|", "\\|").replace("\n", " ")
    return text


def link(value: object) -> str:
    text = str(value)
    if text.startswith("https://"):
        return f"<{text}>"
    return cell(text)


def repository_url(value: object) -> str | None:
    if isinstance(value, dict):
        value = value.get("url")
    if not isinstance(value, str) or not value:
        return None
    if value.startswith("git+"):
        value = value[4:]
    if value.startswith("git://"):
        value = "https://" + value[6:]
    value = re.sub(r"\.git$", "", value.rstrip("/"))
    return value or None


def pnpm_packages(path: Path) -> list[tuple[str, str, str]]:
    # pnpm v9 package keys are the only two-space mappings before `snapshots`.
    # Avoid a YAML dependency while retaining quoted/scoped-key support.
    entries: list[tuple[str, str, str]] = []
    in_packages = False
    pattern = re.compile(r"^  ('[^']+'|\"[^\"]+\"|[^:\s][^:]*):$")
    for line in path.read_text(encoding="utf-8").splitlines():
        if line == "packages:":
            in_packages = True
            continue
        if in_packages and line and not line.startswith(" "):
            break
        if not in_packages:
            continue
        match = pattern.match(line)
        if not match:
            continue
        raw = match.group(1)
        key = ast.literal_eval(raw) if raw[:1] in {"'", '"'} else raw
        if "@" not in key:
            continue
        name, separator, selector = key.rpartition("@")
        if not separator or not name:
            raise ValueError(f"Unsupported pnpm package key: {key}")
        version = selector.split("(", 1)[0]
        entries.append((name, version, selector))
    if not entries:
        raise ValueError("No pnpm packages found")
    return sorted(entries, key=lambda item: (item[0].casefold(), item[1], item[2]))


def cargo_rows(path: Path) -> tuple[list[dict[str, object]], int]:
    locked = tomllib.loads(path.read_text(encoding="utf-8"))
    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--offline", "--format-version", "1"],
            cwd=ROOT,
            text=True,
        )
    )
    manifests = {
        (package["name"], package["version"]): package for package in metadata["packages"]
    }
    rows: list[dict[str, object]] = []
    for package in locked["package"]:
        key = (package["name"], package["version"])
        manifest = manifests[key]
        local = "source" not in package
        license_value = manifest.get("license")
        repository = repository_url(manifest.get("repository"))
        rows.append(
            {
                "name": package["name"],
                "version": package["version"],
                "license": license_value or "Unconfirmed (not declared in cached manifest)",
                "repository": repository or ("Local package; no upstream URL" if local else "Unconfirmed (not declared in cached manifest)"),
                "evidence": "Root Cargo.lock + local workspace manifest" if local else "Root Cargo.lock + cached crates.io manifest",
                "audit": "Unconfirmed: see P6_SECURITY_REPORT.md for RustSec audit result",
                "source": "local" if local else "registry",
            }
        )
    rows.sort(key=lambda row: (str(row["name"]).casefold(), str(row["version"])))
    return rows, sum(row["source"] == "registry" for row in rows)


def fetch_registry(name: str) -> tuple[str, dict[str, object] | str]:
    url = "https://registry.npmjs.org/" + urllib.parse.quote(name, safe="@")
    request = urllib.request.Request(
        url, headers={"Accept": "application/json", "User-Agent": "PrivateVault-P6-inventory/1.0"}
    )
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return name, json.load(response)
    except Exception as error:  # Preserve failures as unconfirmed inventory data.
        return name, f"{type(error).__name__}: {error}"


def npm_rows(entries: list[tuple[str, str, str]]) -> tuple[list[dict[str, object]], list[str]]:
    names = sorted({name for name, _, _ in entries})
    packuments: dict[str, dict[str, object] | str] = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=12) as pool:
        for name, result in pool.map(fetch_registry, names):
            packuments[name] = result

    rows: list[dict[str, object]] = []
    failures: list[str] = []
    for name, version, selector in entries:
        packument = packuments[name]
        if isinstance(packument, str):
            failures.append(f"{name}@{version}: {packument}")
            rows.append(
                {
                    "name": name,
                    "version": version,
                    "selector": selector,
                    "license": "Unconfirmed (registry metadata unavailable)",
                    "repository": "Unconfirmed (registry metadata unavailable)",
                    "evidence": "pnpm-lock.yaml only",
                    "audit": "Unconfirmed: package metadata unavailable",
                }
            )
            continue
        version_info = packument.get("versions", {}).get(version)
        if not isinstance(version_info, dict):
            failures.append(f"{name}@{version}: exact version absent from registry packument")
            version_info = {}
        license_value = version_info.get("license")
        if isinstance(license_value, dict):
            license_value = license_value.get("type")
        repository = repository_url(version_info.get("repository"))
        evidence = "pnpm-lock.yaml + official npm registry metadata" if version_info else "pnpm-lock.yaml only"
        rows.append(
            {
                "name": name,
                "version": version,
                "selector": selector,
                "license": license_value or "Unconfirmed (not declared in registry metadata)",
                "repository": repository or "Unconfirmed (not declared in registry metadata)",
                "evidence": evidence,
                "audit": "Unconfirmed generally; pnpm audit reported 0 for lock snapshot",
            }
        )
    return rows, failures


def table(rows: list[dict[str, object]], npm: bool = False) -> str:
    headers = ["Package", "Exact version"]
    if npm:
        headers.append("Lock selector")
    headers += ["Declared license", "Upstream repository", "Evidence", "Advisory/audit coverage"]
    lines = ["| " + " | ".join(headers) + " |", "|" + "|".join(["---"] * len(headers)) + "|"]
    for row in rows:
        values: list[object] = [row["name"], row["version"]]
        if npm:
            values.append(row["selector"])
        values += [row["license"], row["repository"], row["evidence"], row["audit"]]
        rendered = []
        for header, value in zip(headers, values):
            rendered.append(link(value) if header == "Upstream repository" else cell(value))
        lines.append("| " + " | ".join(rendered) + " |")
    return "\n".join(lines)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, default=ROOT / "docs/DEPENDENCIES.md")
    args = parser.parse_args()
    cargo_lock = ROOT / "Cargo.lock"
    pnpm_lock = ROOT / "apps/desktop/pnpm-lock.yaml"
    cargo, registry_count = cargo_rows(cargo_lock)
    pnpm = pnpm_packages(pnpm_lock)
    npm, failures = npm_rows(pnpm)
    generated = dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat()
    missing_npm = sum(str(row["repository"]).startswith("Unconfirmed") for row in npm)
    missing_cargo = sum(str(row["repository"]).startswith("Unconfirmed") for row in cargo)
    content = f"""# P6 dependency inventory

Generated {generated} by `python fuzz/scripts/dependency_inventory.py` from the actual checked-in lockfiles. Exact versions are lockfile versions, not manifest ranges. Peer-context suffixes are preserved separately for npm. The root Cargo lock includes all resolved target/platform packages; inclusion does not mean every package is linked into this Windows build.

## Provenance and coverage

| Input | SHA-256 | Locked package rows |
|---|---|---:|
| `Cargo.lock` | `{sha256(cargo_lock)}` | {len(cargo)} ({registry_count} registry, {len(cargo) - registry_count} local workspace) |
| `apps/desktop/pnpm-lock.yaml` | `{sha256(pnpm_lock)}` | {len(npm)} |

- Cargo license/repository declarations come from cached manifests matched to the locked name/version via `cargo metadata --locked --offline`; {missing_cargo} registry rows lack a declared upstream URL.
- npm license/repository declarations come from official registry metadata for the exact locked version; {missing_npm} rows lack a declared or retrievable upstream URL.
- SPDX expressions are reproduced as declared; they are not independently validated license texts. `Unconfirmed` is intentional where evidence is missing.
- Security advisory/audit coverage is **unconfirmed** unless separately evidenced in [P6_SECURITY_REPORT.md](P6_SECURITY_REPORT.md). An audit snapshot is not proof that no vulnerabilities exist.
- Scope excludes the new isolated `fuzz/Cargo.lock` and `crates/vault-testkit/runner/Cargo.lock`; these were created for P6 tooling and do not alter the root lock. Registry metadata fetch failures this run: {len(failures)}.

## Cargo (root lockfile)

{table(cargo)}

## pnpm (desktop lockfile)

{table(npm, npm=True)}
"""
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(content, encoding="utf-8")
    print(f"wrote {args.output}: cargo={len(cargo)}, npm={len(npm)}, metadata_failures={len(failures)}")
    if failures:
        print("Registry metadata failures:")
        for failure in failures:
            print(f"- {failure}")


if __name__ == "__main__":
    main()
