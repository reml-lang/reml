// サイト内のページとアンカー、自リポジトリを参照するリンク、script 要素がないことを検査する。
import { readdirSync, readFileSync, existsSync } from 'node:fs';
import path from 'node:path';
import { COMMIT, REPO, committed, isPrivateLink } from '../src/lib/repository.mjs';

const dist = path.resolve('dist');
const files = readdirSync(dist, { recursive: true }).filter((f) => f.endsWith('.html'));
if (!files.length) throw new Error('サイトに HTML がありません');
const html = new Map(files.map((f) => ['/' + f.replace(/index\.html$/, ''), readFileSync(path.join(dist, f), 'utf8')]));
const ids = new Map([...html].map(([url, text]) => [url, new Set([...text.matchAll(/\s(?:id|name)="([^"]*)"/g)].map((m) => m[1]))]));

const missingPages = [];
const missingAnchors = [];
const missingSources = [];
let sources = 0;
let scripts = 0;
for (const [url, text] of html) {
  scripts += (text.match(/<script\b/g) ?? []).length;
  for (const [, href] of text.matchAll(/<(?:a|img)\s[^>]*?(?:href|src)="([^"]*)"/g)) {
    if (isPrivateLink(href)) {
      missingSources.push(url + ' → ' + href);
      continue;
    }
    if (href.startsWith(REPO + '/')) {
      const source = href.slice(REPO.length + 1).match(/^(?:blob|tree|raw)\/([^/]+)\/([^?#]+)/);
      // 公開する原稿リンクは生成時と同じコミットだけを参照する。
      if (source) {
        sources++;
        if (source[1] !== COMMIT || !committed.has(decodeURI(source[2]).replace(/\/$/, ''))) {
          missingSources.push(`${url} → ${href}`);
        }
      }
      continue;
    }
    if (!href.startsWith('/') && !href.startsWith('#')) continue;
    const [target, hash] = href.split('#');
    const to = target || url;
    if (!html.has(to) && !existsSync(path.join(dist, to))) missingPages.push(`${url} → ${href}`);
    else if (hash && !ids.get(to)?.has(decodeURIComponent(hash))) missingAnchors.push(`${url} → ${href}`);
  }
}
console.log(`ページ ${files.length} / script 要素 ${scripts} / 行き先なし ${missingPages.length} / アンカーなし ${missingAnchors.length} / GitHub 参照 ${sources} / 参照先なし ${missingSources.length}`);
for (const line of [...missingPages, ...missingAnchors, ...missingSources].slice(0, 40)) console.log('  ' + line);
if (!files.length || missingPages.length || missingAnchors.length || missingSources.length || scripts) process.exitCode = 1;
