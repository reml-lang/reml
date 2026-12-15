"""Ubuntu / Debian の開発機で、移設物が使う OS ライブラリと表示文書を記録する。"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


def run(*command):
    return subprocess.check_output(command, text=True, env={
        'LC_ALL': 'C', 'PATH': '/usr/sbin:/usr/bin:/sbin:/bin',
    })


def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            h.update(block)
    return h.hexdigest()


def dependencies(binary):
    # 対象は今回のビルドで自分が用意した実行物・共有ライブラリに限る。
    for row in run('ldd', binary).splitlines():
        item = row.strip()
        if not item or item.startswith('linux-vdso.so.'):
            continue
        name, separator, value = item.partition(' => ')
        if not separator:
            value = name
        match = re.fullmatch(r'(/.+) \(0x[0-9a-fA-F]+\)', value)
        if not match:
            raise ValueError(f'{binary.name} の参照先を確認できません {item}')
        path = Path(match[1])
        yield (name if separator else path.name), path.resolve(strict=True)


def owners(files):
    # /lib と /usr/lib を統合した環境でもインストール時のパスを引けるようにする。
    paths = {str(p) for p in files}
    paths.update(p[4:] for p in list(paths) if p.startswith(('/usr/lib/', '/usr/lib64/')))
    result = subprocess.run(['dpkg-query', '-S', *sorted(paths)], capture_output=True,
                            text=True, env={'LC_ALL': 'C', 'PATH': '/usr/bin:/bin'})
    if result.returncode not in (0, 1):
        raise ValueError(result.stderr)
    found = {}
    for row in result.stdout.splitlines():
        package, sep, name = row.partition(': ')
        if not sep or name not in paths:
            continue
        path = Path(name).resolve()
        if not re.fullmatch(r'[a-z0-9][a-z0-9.+-]*(?::[a-z0-9-]+)?', package):
            raise ValueError(f'{path} の所有者が一意に決まりません {package}')
        if found.setdefault(path, package) != package:
            raise ValueError(f'{path} の所有者が競合しています')
    missing = set(files) - set(found)
    if missing:
        raise ValueError(f'未登録の参照先 {sorted(map(str, missing))}')
    return found


def package_info(package, dest):
    template = '\\t'.join('${' + key + '}' for key in [
        'Version', 'Architecture', 'source:Package', 'source:Version', 'db:Status-Abbrev',
    ])
    version, arch, source, revision, status = run(
        'dpkg-query', '-W', '-f=' + template, package
    ).split('\t')
    if status[1:2] != 'i':
        raise ValueError(f'{package} がインストールされていません')
    notice = Path('/usr/share/doc') / package.split(':')[0] / 'copyright'
    if not notice.stat().st_size:
        raise ValueError(f'空の表示文書 {notice}')
    target = dest / (package.replace(':', '_') + '.txt')
    shutil.copyfile(notice, target)
    return dict(version=version, architecture=arch, source=source, source_version=revision,
                notice=target.name, notice_sha256=digest(target))


def collect(bundle, output, extras):
    bundle = bundle.resolve(strict=True)
    if not bundle.is_dir():
        raise ValueError(f'移設先を指定してください {bundle}')
    programs = [bundle / name for name in ('reml', 'canvas', 'tickets', 'game', 'measure')
                if (bundle / name).is_file()]
    if not programs:
        raise ValueError('移設対象が見つかりません')
    local = sorted((bundle / 'lib').glob('*.so*'))
    binaries = {}
    files = {}
    for binary in programs + local:
        name = str(binary.relative_to(bundle))
        if binary.is_symlink() or not binary.resolve().is_relative_to(bundle):
            raise ValueError(f'移設先の実体を確認できません {name}')
        resolved = {}
        for library, path in dependencies(binary):
            if path.is_relative_to(bundle):
                resolved[library] = dict(bundled=str(path.relative_to(bundle)))
            else:
                resolved[library] = dict(system=str(path))
                files.setdefault(path, set()).add(name)
        binaries[name] = dict(sha256=digest(binary), resolved=resolved)
    additional = {path.resolve(strict=True) for path in extras}
    for path in additional:
        files.setdefault(path, set())
    packages = owners(files)
    output.mkdir()
    ledger = {
        'schema': 1,
        'target': run('dpkg', '--print-architecture').strip(),
        'binaries': binaries,
        'system': {
            str(path): dict(sha256=digest(path), package=packages[path],
                            linked_from=sorted(files[path]), additional=path in additional)
            for path in sorted(files)
        },
        'packages': {
            pkg: package_info(pkg, output) for pkg in sorted(set(packages.values()))
        },
    }
    (output / 'index.json').write_text(json.dumps(ledger, ensure_ascii=False, indent=2) + '\n',
                                       encoding='utf-8')
    print(f"移設対象 {len(binaries)}件、OS のファイル {len(files)}件、表示文書 {len(ledger['packages'])}件")


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('bundle', type=Path, help='自分で構築した移設先')
    parser.add_argument('output', type=Path, help='新規の出力ディレクトリ')
    parser.add_argument('--extra', type=Path, action='append', default=[],
                        help='ヘッダーや起動時の動的リンク一覧に現れない OS 側の追加ファイル')
    parser.add_argument('--verify', action='store_true',
                        help='同じ環境で記録した台帳、表示文書、参照先との一致を確認する')
    args = parser.parse_args()
    if args.verify:
        with tempfile.TemporaryDirectory() as temp:
            rebuilt = Path(temp) / 'system'
            collect(args.bundle, rebuilt, args.extra)
            for item in rebuilt.iterdir():
                actual = args.output / item.name
                if not actual.is_file() or actual.is_symlink() or digest(item) != digest(actual):
                    raise SystemExit(f'依存物または表示文書が一致しません {item.name}')
            if set(p.name for p in rebuilt.iterdir()) != set(p.name for p in args.output.iterdir()):
                raise SystemExit('表示文書の一覧が一致しません')
    else:
        collect(args.bundle, args.output, args.extra)
