import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';

// キーは従来の公開パス、値はリポジトリ内の原稿。表示用には逆引きする。
export function referenceIds(root) {
  const index = path.join(root, 'docs/reference/pages.json');
  if (!existsSync(index) && existsSync(path.join(root, 'docs/reference/stdlib/stdlib-overview.md'))) return new Map();
  const entries = JSON.parse(readFileSync(index, 'utf8'));
  const ids = new Map();
  for (const [id, source] of Object.entries(entries)) {
    if (!id.startsWith('docs/reference/') || !id.endsWith('.md') || !source.endsWith('.md')
        || [id, source].some((p) => path.posix.normalize(p) !== p || p.startsWith('../') || path.isAbsolute(p))) {
      throw new Error(`参照資料の対応表に不正なパスがあります: ${id} → ${source}`);
    }
    if (ids.has(source)) throw new Error(`原稿が重複しています: ${source}`);
    ids.set(source, id);
  }
  return ids;
}
