#!/usr/bin/env python3
"""Unicodeの類似字形データとUCDから識別子比較用の表を生成する。"""

import hashlib
from pathlib import Path
import sys

from generate_unicode_case_tables import VERSION, emit_mapping, emit_property, rows


CONFUSABLES_SHA256 = "091c7f82fc39ef208faf8f94d29c244de99254675e09de163160c810d13ef22a"


def main(confusables_path, ucd_directory):
    raw = confusables_path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != CONFUSABLES_SHA256:
        raise ValueError(f"SHA-256 が一致しません: {confusables_path}")

    mappings = {}
    for line in raw.decode("utf-8-sig").splitlines():
        data = line.partition("#")[0].strip()
        if data:
            source, target, _ = (part.strip() for part in data.split(";"))
            mappings[source] = target

    default_ignorable = []
    for value, name, *_ in rows(ucd_directory, "DerivedCoreProperties"):
        if name == "Default_Ignorable_Code_Point":
            first, _, last = value.partition("..")
            default_ignorable.append((first, last or first))

    print("// dev/scripts/generate_unicode_confusable_tables.py で生成。")
    print(f"// Unicode {VERSION} https://www.unicode.org/Public/{VERSION}/security/")
    print("// © 2025 Unicode®, Inc. https://www.unicode.org/license.txt")
    emit_mapping("CONFUSABLES", mappings)
    emit_property("DEFAULT_IGNORABLE", default_ignorable)


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
