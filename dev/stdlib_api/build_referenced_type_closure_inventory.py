#!/usr/bin/env python3
"""v3署名・型宣言から、参照されるnamed typeの閉包を検査する。"""
from __future__ import annotations

import argparse
import json
from collections import defaultdict
from pathlib import Path


REPO = Path(__file__).resolve().parents[2]
DATA = REPO / "libraries/std/api"
FAMILY_ROOT = REPO / "compiler/contracts/data/stdlib/v3/families"
PACKAGE_ROOT = REPO / "libraries/plugins"
OUTPUT = DATA / "referenced-type-closure-inventory.json"

# 標準ライブラリの独立type surfaceではなく、言語コアが提供する型だけを置く。
# 追加時は仕様ownerとfrontend ownerの双方を必須とする。
INTRINSIC_TYPES = {
    **{
        name: {
            "specOwner": "spec/values/values-and-types.md",
            "frontendOwner": "compiler/analysis/src/typeck/driver.rs",
            "reason": "フロントエンドが基本型の注釈として解決する固定幅数値型またはレイアウト型",
        }
        for name in (
            "Int8", "Int16", "Int32", "Int64", "UInt8", "UInt16", "UInt32", "UInt64",
            "Float32", "Float64", "MemoryOffset", "MemorySize",
        )
    },
    "ReadOnlySlice": {
        "specOwner": "spec/control/bindings-and-ownership.md",
        "frontendOwner": "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs",
        "reason": "契約の内部名であり、要素型を一つ受け取り読み取り専用の借用スライスに解決する",
    },
    "Bool": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck",
        "reason": "言語コアの真偽値型であり、stdlib独立surfaceではない",
    },
    "Bytes": {
        "specOwner": "spec/values/text-and-unicode.md",
        "frontendOwner": "compiler/analysis/src/typeck",
        "reason": "言語コアのbyte列型であり、stdlib独立surfaceではない",
    },
    "Float": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck",
        "reason": "言語レベル数値型であり、stdlib独立surfaceではない",
    },
    "Int": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck",
        "reason": "言語レベル数値型であり、stdlib独立surfaceではない",
    },
    "isize": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck/driver.rs",
        "reason": "言語コアのplatform幅符号付き整数型であり、stdlib独立surfaceではない",
    },
    "Slice": {
        "specOwner": "spec/control/bindings-and-ownership.md",
        "frontendOwner": "compiler/analysis/src/typeck",
        "reason": "言語コアの借用slice型であり、stdlib独立surfaceではない",
    },
    "Str": {
        "specOwner": "spec/values/text-and-unicode.md",
        "frontendOwner": "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs",
        "reason": "言語コアの文字列borrow viewであり、stdlib独立surfaceではない",
    },
    "Text": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck/driver.rs",
        "reason": "言語コア文字列Stringと同じ型identityへ正規化される互換表記であり、stdlib独立surfaceではない",
    },
    "UInt": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck",
        "reason": "言語レベル整数型であり、stdlib独立surfaceではない",
    },
    "USize": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck/driver.rs",
        "reason": "言語コアのplatform幅符号なし整数usizeと同じ型identityへ正規化される互換表記であり、stdlib独立surfaceではない",
    },
    "U8": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs",
        "reason": "言語コアの固定幅符号なし8-bit整数aliasであり、stdlib独立surfaceではない",
    },
    "u8": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck/driver.rs",
        "reason": "言語コアの固定幅符号なし8-bit整数型であり、stdlib独立surfaceではない",
    },
    "u32": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck",
        "reason": "言語コアの固定幅符号なし整数型であり、stdlib独立surfaceではない",
    },
    "u16": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck",
        "reason": "言語コアの固定幅符号なし整数型であり、stdlib独立surfaceではない",
    },
    "u64": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck",
        "reason": "言語コアの固定幅符号なし整数型であり、stdlib独立surfaceではない",
    },
    "usize": {
        "specOwner": "spec/values/values-and-types.md",
        "frontendOwner": "compiler/analysis/src/typeck",
        "reason": "言語コアのplatform幅符号なし整数型であり、stdlib独立surfaceではない",
    },
}


def walk(value):
    if isinstance(value, dict):
        yield value
        for child in value.values():
            yield from walk(child)
    elif isinstance(value, list):
        for child in value:
            yield from walk(child)


def build() -> dict:
    declared: dict[str, set[str]] = defaultdict(set)
    declared_surface_keys: set[str] = set()
    referenced: dict[str, set[str]] = defaultdict(set)
    paths = [*FAMILY_ROOT.glob("*.json"), *PACKAGE_ROOT.glob("*/reml-official-*.json")]
    for path in sorted(paths):
        document = json.loads(path.read_text(encoding="utf-8"))
        for node in walk(document):
            surface_key = node.get("surfaceKey")
            if isinstance(surface_key, str) and surface_key.startswith("type:"):
                declared_surface_keys.add(surface_key)
                declared[surface_key.split(":", 1)[1].rsplit(".", 1)[-1]].add(path.stem)
            if node.get("kind") == "named" and isinstance(node.get("path"), str):
                referenced[node["path"].rsplit(".", 1)[-1]].add(path.stem)

    missing = sorted(set(referenced) - set(declared) - set(INTRINSIC_TYPES))
    return {
        "schemaVersion": "reml.stdlib-referenced-type-closure/1",
        "status": "OPEN" if missing else "CLOSED",
        "declaredTypeSurfaceCount": len(declared_surface_keys),
        "referencedNamedTypeCount": len(referenced),
        "intrinsicAllowlist": [
            {"name": name, **INTRINSIC_TYPES[name]} for name in sorted(INTRINSIC_TYPES)
        ],
        "unresolvedReferencedTypes": [
            {
                "name": name,
                "referencingFamilies": sorted(referenced[name]),
                "decisionOwner": "P06-signature-type-closure",
                "requiredDecision": "public type surfaceとして追加するか、署名を既存型へ修正する",
            }
            for name in missing
        ],
        "counts": {
            "intrinsicAllowlist": len(INTRINSIC_TYPES),
            "unresolvedReferencedTypes": len(missing),
        },
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    inventory = build()
    rendered = json.dumps(inventory, ensure_ascii=False, indent=2) + "\n"
    if args.check:
        if inventory["status"] != "CLOSED":
            raise SystemExit("標準ライブラリの署名に未解決の型が含まれています")
        if not OUTPUT.exists() or OUTPUT.read_text(encoding="utf-8") != rendered:
            raise SystemExit("referenced type closure inventory drift")
        print("referenced type closure inventory: OK")
        return
    OUTPUT.write_text(rendered, encoding="utf-8")
    print(OUTPUT)


if __name__ == "__main__":
    main()
