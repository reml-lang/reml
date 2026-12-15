// 配置変更の前後で、既存の URL、アンカー、原稿リンク、埋め込み例と出力を比較する。
import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { isDeepStrictEqual } from 'node:util';
import { sourceKey } from '../../../../dev/scripts/readme.mjs';
import { referenceIds } from '../src/lib/reference-paths.mjs';

const [before, after] = process.argv.slice(2);
if (!before || !after) throw new Error('比較元と比較先の dist ディレクトリを指定してください。');
const references = referenceIds(path.resolve(import.meta.dirname, '../../../..'));

function pages(dir) {
  const files = readdirSync(dir, { recursive: true }).filter((file) => file.endsWith('.html'));
  if (!files.length) throw new Error(`${dir} に HTML がありません。`);
  return new Map(files.map((file) => {
    const html = readFileSync(path.join(dir, file), 'utf8');
    const anchors = [...html.matchAll(/\s(?:id|name)="([^"]+)"/g)].map((m) => m[1]).sort();
    // 版と原稿の移設分だけを比較から外す。リンク先自体は check-dist で検査する。
    const sources = [...html.matchAll(/<a href="[^"]+\/blob\/[^/]+\/([^"]+)">原稿を見る/g)]
      .map((m) => sourceKey(m[1]))
      .map((key) => references.get(key) ?? key.replace(/^docs\/spec\//, 'spec/'));
    const code = [...html.matchAll(/<figure class="code">([\s\S]*?)<\/figure>/g)].map((m) => m[1]);
    const examples = [...html.matchAll(/<p class="example-source">(.+?)<\/p>/g)]
      .map((m) => m[1].replace(/<[^>]+>/g, '').replace(/（未コミット）$/, '')
        .replace(' — examples/docs-examples/', ' — tests/conformance/documents/'));
    return ['/' + file.replace(/index\.html$/, ''), { anchors, sources, code, examples }];
  }));
}

const original = pages(before);
const current = pages(after);
for (const url of new Set([...original.keys(), ...current.keys()])) {
  const left = original.get(url);
  const right = current.get(url);
  if (!left || !right) {
    console.error(url, left ? 'ページがなくなりました' : 'ページが増えました');
    process.exitCode = 1;
    continue;
  }
  for (const key of Object.keys(left)) {
    if (isDeepStrictEqual(left[key], right[key])) continue;
    console.error(url, key, 'に差があります');
    process.exitCode = 1;
  }
}
const total = (key) => [...current.values()].reduce((n, page) => n + page[key].length, 0);
console.log(`ページ ${current.size} / アンカー ${total('anchors')} / 原稿リンク ${total('sources')} / コードブロック ${total('code')} / 埋め込み ${total('examples')}`);
