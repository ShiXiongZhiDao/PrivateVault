#!/usr/bin/env python3
"""Generate a portable SHA256SUMS file using only the Python standard library."""

import argparse
import hashlib
import os
import tempfile
from pathlib import Path


def parse_args():
    parser = argparse.ArgumentParser(
        description="Hash one or more files into a sorted SHA256SUMS manifest."
    )
    parser.add_argument(
        "-o",
        "--output",
        type=Path,
        default=Path("SHA256SUMS"),
        help="manifest path (default: SHA256SUMS)",
    )
    parser.add_argument("files", nargs="+", type=Path, help="files to hash")
    return parser.parse_args()


def collect_files(inputs, output):
    output_path = output.resolve()
    files = {}
    names = {}

    for input_path in inputs:
        path = input_path.resolve()
        if not path.is_file():
            raise ValueError("not a regular file: {0}".format(input_path))
        if path == output_path:
            raise ValueError("the output manifest cannot also be an input: {0}".format(input_path))

        name = path.name
        if not name or any(character in name for character in "\r\n\\"):
            raise ValueError("filename cannot be represented portably: {0}".format(input_path))
        folded_name = name.casefold()
        if folded_name in names and names[folded_name] != path:
            raise ValueError("duplicate case-insensitive filename: {0}".format(name))
        if path in files:
            continue
        names[folded_name] = path
        files[path] = name

    return sorted(files.items(), key=lambda item: (item[1].casefold(), item[1]))


def sha256_file(path):
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def write_manifest(output, files):
    temporary_path = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w",
            encoding="utf-8",
            newline="\n",
            dir=str(output.parent),
            prefix=output.name + ".",
            suffix=".tmp",
            delete=False,
        ) as temporary:
            temporary_path = Path(temporary.name)
            for path, name in files:
                temporary.write("{0}  {1}\n".format(sha256_file(path), name))
        os.replace(str(temporary_path), str(output))
    finally:
        if temporary_path is not None and temporary_path.exists():
            temporary_path.unlink()


def main():
    args = parse_args()
    try:
        files = collect_files(args.files, args.output)
        write_manifest(args.output, files)
    except (OSError, ValueError) as error:
        raise SystemExit("generate_checksums.py: {0}".format(error))
    print("Wrote {0} ({1} file(s))".format(args.output, len(files)))


if __name__ == "__main__":
    main()
