// リポジトリ内の Markdown から目次・URL・HTML を組み立てる。
// 原稿はコピーしない。目次は各セクションの日本語版 README から作る。
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import MarkdownIt from 'markdown-it';
import { COMMIT, REPO, ROOT, committed, git, isPrivateLink } from './repository.mjs';
import { japaneseSource, sourceKey } from '../../../../../dev/scripts/readme.mjs';
import { referenceIds } from './reference-paths.mjs';

// Vite はパターンの共通の親から探索する。ルートの target や reports をたどらないよう
// 原稿のあるディレクトリごとに読み込む。キーはリポジトリからの相対パスで統一する。
const raw = {
  ...import.meta.glob('./docs/site/*.md', { base: '../../../../..', query: '?raw', import: 'default', eager: true }),
  ...import.meta.glob('./docs/examples/**/*.md', { base: '../../../../..', query: '?raw', import: 'default', eager: true }),
  ...import.meta.glob('./docs/reference/**/*.md', { base: '../../../../..', query: '?raw', import: 'default', eager: true }),
  ...import.meta.glob([
    './docs/spec/README.md',
    './docs/spec/{boundaries,compile-time,control,grammar,source,values}/*.md',
  ], { base: '../../../../..', query: '?raw', import: 'default', eager: true }),
  ...import.meta.glob([
    './spec/README.md',
    './spec/README.ja.md',
    './spec/{boundaries,compile-time,control,grammar,source,values}/*.md',
  ], { base: '../../../../..', query: '?raw', import: 'default', eager: true }),
  ...import.meta.glob([
    './docs/books/README.md',
    './docs/books/{programming,compiler}/README.md',
    './docs/books/{programming,compiler}/volumes/*.md',
  ], { base: '../../../../..', query: '?raw', import: 'default', eager: true }),
};

// 参照資料は対応表に登録した原稿だけを読み取る。モジュールの内部資料は掲載しない。
const references = referenceIds(ROOT);
for (const [source, id] of references) {
  if (source === id) continue;
  const file = japaneseSource(source, (name) => existsSync(path.join(ROOT, name)));
  raw['./' + file] = readFileSync(path.join(ROOT, file), 'utf8');
}

export const SECTIONS = [
  { key: 'examples', title: 'コード例', dir: 'docs/examples' },
  { key: 'spec', title: '言語仕様', dir: 'spec' },
  { key: 'reference', title: '参照資料', dir: 'docs/reference' },
  { key: 'books', title: '書籍', dir: 'docs/books' },
];

/** 初回の一括取り込みを除き、各原稿の最終変更日を記録する。 */
const updated = new Map();
if (COMMIT) {
  let date = '';
  for (const line of git('-C', ROOT, 'log', '--min-parents=1', '--format=@%cs', '--name-only', '--', 'spec', 'docs/spec', 'docs/reference', 'docs/site', 'docs/examples', 'docs/books', ...references.keys()).split('\n')) {
    if (line.startsWith('@')) date = line.slice(1);
    else if (line && !updated.has(line)) updated.set(line, date);
  }
}

// 仕様の移動中も、旧・新の相対リンクが同じページを指す。原稿へのリンクは物理パスを使う。
function pageKey(repoPath) {
  const key = sourceKey(repoPath);
  return references.get(key) ?? key.replace(/^docs\/spec(?=\/|$)/, 'spec');
}
const urlOf = (id, section) => {
  if (id === 'docs/site/home.md') return '/';
  const prefix = section.key === 'site' ? '/' : `/${section.key}/`;
  const rel = id.slice(section.dir.length + 1).replace(/\.md$/, '').replace(/(^|\/)README$/, '');
  const clean = section.key === 'books' ? rel.replace(/\/volumes\//, '/') : rel;
  return prefix + (clean ? clean + '/' : '');
};

/** 先頭の YAML フロントマターを取り除き、title があって H1 が無い場合は補う */
function stripFrontmatter(markdown) {
  const text = markdown.replace(/\r\n/g, '\n');
  const match = text.match(/^---\n([\s\S]*?)\n---\n+/);
  if (!match) return text;
  const body = text.slice(match[0].length);
  if (/^#\s+.+/m.test(body)) return body;
  const title = match[1].match(/^title:\s*(.+)$/m)?.[1]?.trim().replace(/^["']|["']$/g, '');
  return title ? `# ${title}\n\n${body}` : body;
}

/** 保存場所に依存しない識別子 → ページ */
export const pages = new Map();
const SITE_INDEX = 'docs/site/README.md';
let siteIndex = '';
for (const [key, markdown] of Object.entries(raw)) {
  if (japaneseSource(key, (name) => Object.hasOwn(raw, name)) !== key) continue;
  const repoPath = key.replace(/^\.\//, '');
  const original = sourceKey(repoPath);
  // GitHub 用の言語切り替えは日本語サイトでは同じページへのリンクになる。
  const cleaned = stripFrontmatter(markdown);
  const source = original === repoPath ? cleaned : cleaned.replace(/^(# [^\n]+\n\n)\[English\]\([^)]+\.md\)\n\n/, '$1');
  if (references.size && repoPath.startsWith('docs/reference/') && !references.has(original)) {
    throw new Error(`公開用の原稿が対応表にありません: ${repoPath}`);
  }
  // docs/site/README.md は原稿の書き方と目次。ページとしては公開しない
  if (original === SITE_INDEX) { siteIndex = source; continue; }
  const title = (source.match(/^#\s+(.+)$/m)?.[1] ?? path.basename(repoPath, '.md')).replace(/\s*\{#[^}]+\}\s*$/, '').replace(/`/g, '');
  const id = pageKey(repoPath);
  if (pages.has(id)) throw new Error(`原稿が重複しています: ${pages.get(id).repoPath} と ${repoPath}`);
  const section = SECTIONS.find((s) => id.startsWith(s.dir + '/')) ?? { key: 'site', title: '', dir: 'docs/site' };
  // 移動をコミットするまでの間だけ、現在の HEAD にある移動前の原稿を案内する。
  const previousPath = repoPath.startsWith('spec/') && !references.has(original) ? 'docs/' + repoPath : id;
  // 未コミットの日本語原稿から英語版へのリンクを作らない。
  const sourcePath = committed.has(repoPath) || repoPath !== original ? repoPath : previousPath;
  pages.set(id, {
    repoPath, source, title, section,
    url: urlOf(id, section),
    updated: updated.get(sourcePath) ?? '',
    sourceUrl: committed.has(sourcePath) ? `${REPO}/blob/${COMMIT}/${sourcePath}` : null,
    isIndex: id === `${section.dir}/README.md`,
    isSite: section.key === 'site',
  });
}

/** README の「## 分類」「### 小分類」と箇条書きのリンクから目次を作る */
function buildNav(section) {
  const readme = pages.get(`${section.dir}/README.md`);
  const groups = [];
  const seen = new Set([readme]);
  if (section.key === 'books') {
    for (const line of readme.source.split('\n')) {
      const bookLink = line.match(/^\s*[-*]\s+\[([^\]]+)\]\(([^)#\s]+)\)/);
      if (!bookLink) continue;
      const bookReadme = pages.get(pageKey(path.posix.join(path.posix.dirname(readme.repoPath), bookLink[2])));
      if (!bookReadme || seen.has(bookReadme)) continue;
      seen.add(bookReadme);
      const items = [];
      for (const volLine of bookReadme.source.split('\n')) {
        const item = volLine.match(/^\s*[-*]\s+\[([^\]]+)\]\((volumes\/[^)#\s]+)\)\s*(?:[—–:-]\s*(.*))?$/);
        if (!item) continue;
        const page = pages.get(pageKey(path.posix.join(path.posix.dirname(bookReadme.repoPath), item[2])));
        if (!page || seen.has(page)) continue;
        seen.add(page);
        items.push({ page, label: item[1].replace(/`/g, ''), desc: plain(item[3] ?? '') });
      }
      groups.push({ title: bookLink[1].replace(/`/g, ''), index: bookReadme, items, dirs: new Set() });
    }
  } else {
    let h2 = '';
    let current = null;
    for (const line of readme.source.split('\n')) {
      const heading = line.match(/^(##|###)\s+(.+)$/);
      if (heading) {
        const name = heading[2].replace(/`/g, '').replace(/\s*\{#[^}]+\}$/, '');
        if (heading[1] === '##') h2 = name;
        current = { title: heading[1] === '##' ? name : `${h2} › ${name}`, items: [], dirs: new Set() };
        groups.push(current);
        continue;
      }
      // 本文や表のリンクも含め、この分類が扱うディレクトリを覚えておく
      for (const [, file] of current ? line.matchAll(/\]\(([^)#\s]+\.md)/g) : []) current.dirs.add(path.posix.dirname(path.posix.join(section.dir, file)));
      const item = line.match(/^\s*[-*]\s+\[([^\]]+)\]\(([^)#\s]+)\)\s*(?:[—–-]\s*(.*))?$/);
      if (!item || !current) continue;
      const page = pages.get(pageKey(path.posix.join(path.posix.dirname(readme.repoPath), item[2])));
      if (!page || seen.has(page) || page.section !== section) continue;
      seen.add(page);
      current.items.push({ page, label: item[1].replace(/`/g, ''), desc: plain(item[3] ?? '') });
    }
  }
  const rest = [...pages.values()].filter((p) => p.section === section && !seen.has(p));
  if (rest.length) {
    console.warn(`[nav] ${section.dir}/README.md の目次にないページ: ${rest.map((p) => p.repoPath).join(', ')}`);
    // 箇条書きにないページは、同じディレクトリへリンクしている分類に入れる。なければ「その他」
    const other = { title: 'その他', items: [] };
    for (const page of rest.sort((x, y) => x.repoPath.localeCompare(y.repoPath))) {
      const dir = path.posix.dirname(pageKey(page.repoPath));
      const home = (dir !== section.dir && groups.find((g) => g.dirs.has(dir))) || other;
      home.items.push({ page, label: page.title, desc: '' });
    }
    groups.push(other);
  }
  return { ...section, index: readme, groups: groups.filter((g) => g.items.length) };
}

function plain(text) {
  return text.replace(/\[([^\]]+)\]\([^)]*\)/g, '$1').replace(/[`*]/g, '');
}

export const nav = SECTIONS.map(buildNav);

/** 入口ページ。順序と表示名は docs/site/README.md の「## ページ」の箇条書きに従う */
export const sitePages = [...siteIndex.matchAll(/^- \[([^\]]+)\]\(([^)]+\.md)\)/gm)].map(([, label, file]) => {
  const page = pages.get(pageKey(`docs/site/${file}`));
  if (!page) throw new Error(`docs/site/README.md の目次にあるファイルがありません: ${file}`);
  return { label, page };
});

/** GitHub と同じ規則の見出し ID */
const slug = (text) => text.trim().toLowerCase().replace(/[^\p{L}\p{M}\p{N}\p{Pc}\- ]/gu, '').replace(/ /g, '-');

const KEYWORDS = new Set(('fn let var type alias struct enum match with if then else for in while loop return break continue use as module pub ' +
  'trait impl where effect handle handler do resume async await spawn join yield unsafe extern defer try test expect require comptime const true false self').split(' '));
const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

/** Reml の簡易な色分け（キーワードは太字、コメントは灰色） */
function highlightReml(code) {
  return code.replace(/(\/\/[^\n]*|\/\*[\s\S]*?\*\/)|("(?:\\.|[^"\\\n])*")|([A-Za-z_]\w*)|([\s\S])/g, (m, comment, string, word) => {
    if (comment) return `<span class="c">${esc(m)}</span>`;
    if (word && KEYWORDS.has(word)) return `<b>${m}</b>`;
    return esc(m);
  });
}

const md = new MarkdownIt({ html: true, linkify: false });
md.renderer.rules.fence = (tokens, i) => {
  const lang = tokens[i].info.trim().split(/\s+/)[0];
  const body = lang === 'reml' ? highlightReml(tokens[i].content) : esc(tokens[i].content);
  return `<figure class="code">${lang ? `<figcaption>${esc(lang)}</figcaption>` : ''}<pre><code>${body}</code></pre></figure>\n`;
};
md.renderer.rules.table_open = () => '<div class="table-wrap"><table>\n';
md.renderer.rules.table_close = () => '</table></div>\n';

/** 原稿内の相対リンクを、公開ページならサイト内 URL、それ以外は GitHub の URL に置き換える */
function resolveLink(href, page) {
  if (isPrivateLink(href)) return null;
  if (/^([a-z]+:|\/\/|#)/i.test(href)) return href;
  const [file, hash] = href.split('#');
  const target = path.posix.normalize(path.posix.join(path.posix.dirname(page.repoPath), decodeURI(file)));
  const suffix = hash ? `#${hash}` : '';
  const id = pageKey(target);
  const hit = pages.get(id) ?? pages.get(path.posix.join(id, 'README.md'));
  if (hit) return hit.url + suffix;
  if (!COMMIT) return null;
  // 検証記録や分離済みの資料は本文の説明だけを残す。未コミットの作例も同じ扱い。
  if (!committed.has(target) && (/^(reports|docs\/(notes|plans))\//.test(target) || existsSync(path.join(ROOT, target)))) return null;
  return `${REPO}/blob/${COMMIT}/${encodeURI(target)}${suffix}`;
}

/**
 * コードと入出力へのリンクは、ファイルの中身を埋め込む。
 * - どのページでも、リンクひとつだけの段落は中身に置き換える
 * - コード例のページでは、その例のフォルダ内（compare/ を除く）へのリンクをすべて対象にする。
 *   リンクだけの段落は中身に置き換え、文章中のリンクは段落の直後に中身を足す
 */
function embedExamples(tokens, page, Token) {
  const isExample = page.section.key === 'examples' && !page.isIndex;
  const dir = path.posix.dirname(page.repoPath);
  const shown = new Set();
  const html = (content) => Object.assign(new Token('html_block', '', 0), { content });
  for (let i = 0; i + 2 < tokens.length; i++) {
    if (tokens[i].type !== 'paragraph_open') continue;
    const kids = tokens[i + 1].children ?? [];
    const links = [];
    let linksOnly = true;
    let open = null;
    for (const kid of kids) {
      if (kid.type === 'link_open') links.push(open = { href: kid.attrGet('href'), label: '' });
      else if (kid.type === 'link_close') open = null;
      else if (open) open.label += kid.content;
      else if (!/^[\s·|]*$/.test(kid.content)) linksOnly = false;
    }
    const files = links
      // 規則から参照する機械可読の期待値も、リンクだけの段落なら読めるようにする。
      .filter((l) => (/\.(reml|c|stdout|txt)$/.test(l.href)
        || (page.repoPath.startsWith('spec/') && l.href === 'expectations.json'))
        && !/^[a-z]+:/i.test(l.href))
      .map((l) => ({ ...l, target: path.posix.normalize(path.posix.join(dir, l.href)) }))
      .filter((l) => (linksOnly && links.length === 1)
        || (isExample && l.target.startsWith(`${dir}/`) && !l.target.startsWith(`${dir}/compare/`)));
    const fresh = files.filter((l) => !shown.has(l.target));
    if (!fresh.length) continue;
    const blocks = fresh.flatMap(({ label, target }) => {
      shown.add(target);
      const source = committed.has(target) ? `<a href="${REPO}/blob/${COMMIT}/${encodeURI(target)}">${esc(target)}</a>` : esc(target);
      const fence = new Token('fence', 'code', 0);
      fence.info = /\.(reml|c|json)$/.exec(target)?.[1] ?? 'text';
      fence.content = readFileSync(path.join(ROOT, target), 'utf8');
      return [fence, html(`<p class="example-source">${esc(label)} — ${source}</p>\n`)];
    });
    const replace = linksOnly && files.length === links.length;
    tokens.splice(replace ? i : i + 3, replace ? 3 : 0, ...blocks);
    i += blocks.length + (replace ? -1 : 2);
  }
}

/**
 * ホームのボタンと、小見出し（###）で分けた区画。
 * コードを含む小見出しの並びはタブに、それ以外は横並びにする
 */
function layoutHome(tokens, Token) {
  const html = (content) => Object.assign(new Token('html_block', '', 0), { content });
  const actions = tokens.findIndex((t, i) => t.type === 'paragraph_open' && tokens[i + 1].children?.some((c) => c.type === 'link_open')
    && tokens[i + 1].children.every((c, j, all) => c.type === 'link_open' || c.type === 'link_close' || all[j - 1]?.type === 'link_open' || /^[\s·|]*$/.test(c.content)));
  if (actions >= 0) {
    tokens[actions].attrSet('class', 'actions');
    tokens[actions + 1].children = tokens[actions + 1].children.filter((c, j, all) => c.type !== 'text' || all[j - 1]?.type === 'link_open');
  }
  const out = [];
  let section = [];
  const flush = () => {
    const starts = section.flatMap((t, i) => (t.type === 'heading_open' && t.tag === 'h3' ? [i] : []));
    if (!starts.length) out.push(...section);
    else {
      const groups = starts.map((from, i) => section.slice(from, starts[i + 1] ?? section.length));
      out.push(...section.slice(0, starts[0]));
      out.push(...(section.some((t) => t.type === 'fence') ? tabs(groups, html) : columns(groups, html)));
    }
    section = [];
  };
  for (const token of tokens) {
    if (token.type === 'heading_open' && token.tag === 'h2') flush();
    section.push(token);
  }
  flush();
  return out;
}

const columns = (groups, html) => [
  html('<div class="columns">\n'),
  ...groups.flatMap((g) => [html('<section>\n'), ...g, html('</section>\n')]),
  html('</div>\n'),
];

/** JavaScript を使わないタブ。ラジオボタンの選択に応じて CSS で一つだけ表示する */
function tabs(groups, html) {
  if (groups.length > 5) throw new Error('タブは5個までです（site.css の指定を増やしてください）');
  const buttons = groups.map((g, i) => `<input type="radio" name="tab" id="tab-${i + 1}"${i ? '' : ' checked'}><label for="tab-${i + 1}">${esc(g[1].content)}</label>\n`);
  return [
    html(`<div class="tabs" role="group" aria-label="例の切り替え">\n${buttons.join('')}`),
    ...groups.flatMap((g) => [html('<section>\n'), ...g, html('</section>\n')]),
    html('</div>\n'),
  ];
}

export function render(page) {
  let tokens = md.parse(page.source, {});
  const { Token } = new md.core.State('', md, {});
  embedExamples(tokens, page, Token);
  const headings = [];
  const used = new Map();
  for (let i = 0; i < tokens.length; i++) {
    const token = tokens[i];
    if (token.type === 'heading_open') {
      const inline = tokens[i + 1];
      const explicit = inline.content.match(/\s*\{#([^}]+)\}\s*$/);
      if (explicit) {
        const last = inline.children.at(-1);
        last.content = last.content.replace(/\s*\{#[^}]+\}\s*$/, '');
      }
      const text = inline.children.filter((c) => c.type === 'text' || c.type === 'code_inline').map((c) => c.content).join('');
      let id = explicit?.[1] ?? slug(text);
      const n = used.get(id) ?? 0;
      used.set(id, n + 1);
      if (n) id = `${id}-${n}`;
      token.attrSet('id', id);
      const level = Number(token.tag.slice(1));
      if (level === 2 || level === 3) headings.push({ id, level, text });
    }
    let hideLink = false;
    for (const child of token.children ?? []) {
      if (child.type === 'link_open') {
        const href = resolveLink(child.attrGet('href'), page);
        // Git 管理外の検証結果は説明を残し、リンクだけを外す。
        hideLink = href === null;
        if (hideLink) child.hidden = true;
        else child.attrSet('href', href);
      }
      if (child.type === 'link_close') child.hidden = hideLink;
      if (child.type === 'image') {
        const src = resolveLink(child.attrGet('src'), page);
        if (!src) throw new Error(`${page.repoPath}: Git 管理外の画像は掲載できません`);
        child.attrSet('src', src.replace('/blob/', '/raw/'));
      }
    }
  }
  if (page.url === '/') tokens = layoutHome(tokens, Token);
  return { html: md.renderer.render(tokens, md.options, {}), headings };
}

/** ページの説明文。本文の最初の段落（引用・箇条書き・リンクだけの段落を除く）を使う */
export function describe(page) {
  const tokens = md.parse(page.source, {});
  for (let i = 0; i + 1 < tokens.length; i++) {
    if (tokens[i].type !== 'paragraph_open' || tokens[i].level !== 0) continue;
    const kids = tokens[i + 1].children ?? [];
    let inLink = false;
    let hasText = false;
    let text = '';
    for (const kid of kids) {
      if (kid.type === 'link_open') inLink = true;
      else if (kid.type === 'link_close') inLink = false;
      else if (kid.type === 'softbreak') text += '\n';
      else if (kid.type === 'text' || kid.type === 'code_inline') {
        text += kid.content;
        if (!inLink && !/^[\s·|、。]*$/.test(kid.content)) hasText = true;
      }
    }
    // 日本語の行の折り返しは空白にしない
    text = text.trim().replace(/(?<=[^\x00-\x7F])\n(?=[^\x00-\x7F])/g, '').replace(/\n/g, ' ');
    // 見出し代わりの短い前置き（「目的:」など）は飛ばす
    if (!hasText || text.length < 8 || /[:：]$/.test(text)) continue;
    return text.length > 120 ? `${text.slice(0, 119)}…` : text;
  }
  return undefined;
}

/** 目次上の現在地（分類・順番・前後） */
export function locate(page) {
  const section = nav.find((s) => s.key === page.section.key);
  const group = section.groups.find((g) => g.index === page || g.items.some((x) => x.page === page));
  if (section.key === 'books') {
    if (page === section.index) {
      const first = section.groups[0];
      return { section, group: undefined, prev: undefined, next: first?.index ? { page: first.index, label: first.title } : first?.items[0] };
    }
    if (group) {
      if (page === group.index) {
        return { section, group, prev: { page: section.index, label: `${section.title}の目次` }, next: group.items[0] };
      }
      const at = group.items.findIndex((x) => x.page === page);
      return {
        section,
        group,
        prev: at > 0 ? group.items[at - 1] : group.index ? { page: group.index, label: group.title } : undefined,
        next: group.items[at + 1],
      };
    }
  }
  const flat = [{ page: section.index, label: `${section.title}の目次` }, ...section.groups.flatMap((g) => g.items)];
  const at = flat.findIndex((x) => x.page === page);
  return { section, group, prev: flat[at - 1], next: flat[at + 1] };
}
