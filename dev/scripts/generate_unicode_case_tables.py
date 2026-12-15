#!/usr/bin/env python3
"""Unicode 17.0.0 の公式 UCD 入力から大小文字変換表を生成する。"""

from collections import defaultdict
import hashlib
from pathlib import Path
import sys


VERSION = "17.0.0"
INPUTS = {
    "CaseFolding": "ff8d8fefbf123574205085d6714c36149eb946d717a0c585c27f0f4ef58c4183",
    "DerivedCoreProperties": "24c7fed1195c482faaefd5c1e7eb821c5ee1fb6de07ecdbaa64b56a99da22c08",
    "SpecialCasing": "efc25faf19de21b92c1194c111c932e03d2a5eaf18194e33f1156e96de4c9588",
    "UnicodeData": "2e1efc1dcb59c575eedf5ccae60f95229f706ee6d031835247d843c11d96470c",
}


def rows(directory, name):
    path = directory / f"{name}-{VERSION}.txt"
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != INPUTS[name]:
        raise ValueError(f"SHA-256 が一致しません: {path}")
    for line in raw.decode("utf-8").splitlines():
        data = line.partition("#")[0].strip()
        if data:
            yield [value.strip() for value in data.split(";")]


def scalar(code):
    return f"\\u{{{code.lower()}}}"


def mapping(codepoints):
    return "".join(map(scalar, codepoints.split()))


def emit_mapping(name, entries):
    print(f"pub(super) const {name}: &[(char, &str)] = &[")
    for source, target in sorted(entries.items(), key=lambda row: int(row[0], 16)):
        print(f"""    ('{scalar(source)}', "{mapping(target)}"),""")
    print("];")


def emit_property(name, ranges):
    print(f"pub(super) const {name}: &[(char, char)] = &[")
    for first, last in ranges:
        print(f"    ('{scalar(first)}', '{scalar(last)}'),")
    print("];")


def main(directory):
    lower = {}
    upper = {}
    for fields in rows(directory, "UnicodeData"):
        source = fields[0]
        if fields[12]:
            upper[source] = fields[12]
        if fields[13]:
            lower[source] = fields[13]
    for source, low, _, up, condition, *_ in rows(directory, "SpecialCasing"):
        if not condition:
            if low != source:
                lower[source] = low
            if up != source:
                upper[source] = up
    fold = {
        source: target
        for source, status, target, *_ in rows(directory, "CaseFolding")
        if status in ("C", "F")
    }
    properties = defaultdict(list)
    for value, name, *_ in rows(directory, "DerivedCoreProperties"):
        if name in ("Cased", "Case_Ignorable"):
            first, _, last = value.partition("..")
            properties[name].append((first, last or first))

    print("// dev/scripts/generate_unicode_case_tables.py で生成。")
    print(f"// Unicode {VERSION} UCD https://www.unicode.org/Public/{VERSION}/ucd/")
    print("// © 2025 Unicode®, Inc. https://www.unicode.org/license.txt")
    print(f'pub(super) const VERSION: &str = "{VERSION}";')
    emit_mapping("LOWERCASE", lower)
    emit_mapping("UPPERCASE", upper)
    emit_mapping("CASEFOLD", fold)
    emit_property("CASED", properties["Cased"])
    emit_property("CASE_IGNORABLE", properties["Case_Ignorable"])


if __name__ == "__main__":
    main(Path(sys.argv[1]))
