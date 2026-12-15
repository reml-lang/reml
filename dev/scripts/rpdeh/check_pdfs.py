#!/usr/bin/env python3
"""RPDEH書籍PDFの文字・リンク・outline・hashを非破壊検査する。"""

from __future__ import annotations

import hashlib
import sys
from pathlib import Path

from pypdf import PdfReader


def inspect(path: Path) -> None:
    reader = PdfReader(path)
    named = reader.named_destinations
    empty_pages: list[int] = []
    links = 0
    missing_destinations: list[str] = []
    for number, page in enumerate(reader.pages, 1):
        if not (page.extract_text() or "").strip():
            empty_pages.append(number)
        for annotation_ref in page.get("/Annots", []):
            annotation = annotation_ref.get_object()
            if annotation.get("/Subtype") != "/Link":
                continue
            links += 1
            destination = annotation.get("/Dest")
            action = annotation.get("/A")
            if destination is None and action is not None:
                action = action.get_object()
                if action.get("/S") == "/GoTo":
                    destination = action.get("/D")
            if isinstance(destination, str) and destination not in named:
                missing_destinations.append(destination)
    outline = reader.outline
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    print(
        f"{path}: pages={len(reader.pages)} empty_text={empty_pages} "
        f"links={links} missing_destinations={len(missing_destinations)} "
        f"outline_items={count_outline(outline)} sha256={digest}"
    )
    if empty_pages or missing_destinations:
        raise SystemExit(1)


def count_outline(items: list) -> int:
    return sum(count_outline(item) if isinstance(item, list) else 1 for item in items)


if __name__ == "__main__":
    for argument in sys.argv[1:]:
        inspect(Path(argument))
