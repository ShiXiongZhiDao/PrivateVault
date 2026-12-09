import argparse
import hashlib
import json
import unicodedata
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("input", type=Path)
parser.add_argument("--output", type=Path, default=Path(__file__).with_name("vectors") / "unicode18-nfc.json")
args = parser.parse_args()

if unicodedata.unidata_version != "15.1.0":
    raise SystemExit(
        "Run with Python 3.13 / Unicode 15.1.0 to reproduce the version-discriminating selection"
    )

raw = args.input.read_bytes()
text = raw.decode("utf-8-sig")
cases = []
for line_number, line in enumerate(text.splitlines(), start=1):
    content = line.split("#", 1)[0].strip()
    if not content or content.startswith("@"):
        continue
    columns = [column.strip() for column in content.split(";")]
    source_points = [int(value, 16) for value in columns[0].split()]
    nfc_points = [int(value, 16) for value in columns[1].split()]
    nfd_points = [int(value, 16) for value in columns[2].split()]
    source = "".join(chr(value) for value in source_points)
    expected = "".join(chr(value) for value in nfc_points)
    if unicodedata.normalize("NFC", source) != expected:
        cases.append(
            {
                "line": line_number,
                "source_hex": "".join(chr(value) for value in source_points).encode("utf-8").hex(),
                "nfd_hex": "".join(chr(value) for value in nfd_points).encode("utf-8").hex(),
                "nfc_hex": expected.encode("utf-8").hex(),
            }
        )

if not cases:
    raise SystemExit("No cases discriminated Unicode 18 from the running Python Unicode tables")

payload = {
    "source": {
        "name": "Unicode 18.0.0 NormalizationTest.txt",
        "url": "https://www.unicode.org/Public/18.0.0/ucd/NormalizationTest.txt",
        "sha256": hashlib.sha256(raw).hexdigest(),
        "unicode_version": "18.0.0",
        "selection": "Rows where Python Unicode 15.1.0 NFC differs from the official Unicode 18.0.0 NFC column",
        "python_unicode_version": unicodedata.unidata_version,
    },
    "case_count": len(cases),
    "cases": cases,
}
args.output.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
print(f"wrote {len(cases)} cases to {args.output}")
