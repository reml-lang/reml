#!/bin/sh
# Ubuntu で $ORIGIN による同梱物と OS の依存関係を照合する。
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
bundle="$work/移設 1"
mkdir -p "$bundle/lib"
printf '%s\n' '#include <stdio.h>' 'int value(void) { puts("OK"); return 42; }' |
    cc -shared -fPIC -o "$bundle/lib/libremldemo.so" -x c -
printf '%s\n' 'extern int value(void); int main(void) { return value() != 42; }' |
    cc -o "$bundle/measure" -x c - -L"$bundle/lib" -lremldemo -Wl,-rpath,'$ORIGIN/lib'
"$bundle/measure"
collector=libraries/native/tests/collect-linux-notices.py
notice="$bundle/system"
check() {
    python3 "$collector" "$bundle" "$notice" --extra /usr/include/AL/al.h "$@"
}
check
check --verify
python3 - "$notice/index.json" <<'PY'
import json, sys
from pathlib import Path
data = json.loads(Path(sys.argv[1]).read_text())
library = 'libremldemo.so'
assert data['binaries']['measure']['resolved'][library] == {'bundled': 'lib/' + library}
header = data['system']['/usr/include/AL/al.h']
assert header['additional'] and not header['linked_from']
assert header['package'].split(':')[0] == 'libopenal-dev'
assert any('measure' in file['linked_from'] for file in data['system'].values())
PY
set -- "$notice"/*.txt
printf '変更\n' >> "$1"
if check --verify 2>"$work/error"; then exit 1; fi
grep -Fq '依存物または表示文書が一致しません' "$work/error"
mv "$bundle/lib/libremldemo.so" "$work/"
if check --verify 2>"$work/error"; then exit 1; fi
grep -Fq 'libremldemo.so => not found' "$work/error"
echo '同梱物と OS の区別、追加ファイル、表示文書の変更と参照先の欠落を確認'
