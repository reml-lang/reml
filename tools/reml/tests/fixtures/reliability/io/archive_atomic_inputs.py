"""アーカイブ展開の公開API対照で使うPOSIX USTARを生成する。"""

import argparse
import io
import tarfile
from pathlib import Path


def entry(name, data=b"", kind=tarfile.REGTYPE, link=""):
    info = tarfile.TarInfo(name)
    info.type = kind
    info.linkname = link
    info.size = len(data)
    return info, data


def write_tar(path, entries):
    with tarfile.open(path, "w", format=tarfile.USTAR_FORMAT) as archive:
        for info, data in entries:
            archive.addfile(info, io.BytesIO(data))


def generate(root):
    root.mkdir(mode=0o700)
    (root / "occupied").mkdir(mode=0o700)
    (root / "occupied" / "marker.txt").write_bytes(b"original")
    (root / "linked-parent").symlink_to("occupied", target_is_directory=True)
    write_tar(root / "clean.tar", [
        entry("sub", kind=tarfile.DIRTYPE), entry("sub/a.txt", b"first"),
        entry("b.txt", b"two"),
    ])
    cases = {
        "parent": entry("../escaped.txt", b"outside"),
        "absolute": entry(str(root / "forbidden.txt"), b"outside"),
        "duplicate": entry("sub/../a.txt", b"copy"),
        "symlink": entry("link", kind=tarfile.SYMTYPE, link="../outside"),
        "hardlink": entry("link", kind=tarfile.LNKTYPE, link="a.txt"),
        "special": entry("fifo", kind=tarfile.FIFOTYPE),
        "limits": entry("b.txt", b"four"),
        "path-limit": entry("long-name.txt", b"x"),
        "truncated": entry("b.txt", b"four"),
        "drive": entry("C:/escaped.txt", b"x"),
        "empty-part": entry("sub//escaped.txt", b"x"),
    }
    for name, problem in cases.items():
        write_tar(root / f"{name}.tar", [entry("a.txt", b"first"), problem])
    truncated = root / "truncated.tar"
    truncated.write_bytes(truncated.read_bytes()[:1538])
    write_tar(root / "unicode.tar", [entry("é.txt", b"first"), entry("e\u0301.txt", b"copy")])
    write_tar(root / "cleanup.tar", [
        entry("keep-on-cleanup", b"first"), entry("../escaped.txt", b"outside"),
    ])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    generate(parser.parse_args().directory)
