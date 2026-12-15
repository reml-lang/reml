'use strict';

const input = document.querySelector('#query');
const body = document.querySelector('#apis');
const count = document.querySelector('#count');
const target = document.querySelector('#target');
const statuses = {
  supported: '対応',
  unsupported: '対象外',
  'not-audited': '未検証',
  not_audited: '未検証',
  experimental: '実験的',
};

function normalize(name) {
  return name.trim().toLowerCase().replaceAll('::', '.');
}

function matches(entry, query) {
  const discovery = entry.discovery ?? {};
  const preferred = [entry.sourcePath, entry.displayName, entry.canonicalName]
    .filter(Boolean).map(normalize);
  const legacy = (discovery.legacyNames ?? []).map(normalize);
  const terms = (discovery.keywords ?? []).map(normalize);
  if (!query || preferred.includes(query)) return 0;
  if (legacy.includes(query) || terms.includes(query)) return 1;
  if (preferred.some((name) => name.startsWith(query))) return 2;
  const fields = [...preferred, ...legacy, ...terms];
  if (query.split(/\s+/).every((word) => fields.some((field) => field.includes(word)))) return 3;
  return null;
}

function append(parent, tag, text) {
  const element = document.createElement(tag);
  element.textContent = text;
  parent.appendChild(element);
  return element;
}

function appendResult(entry, query, names) {
  const discovery = entry.discovery ?? {};
  const row = document.createElement('tr');
  const api = append(row, 'td', '');
  const label = entry.sourcePath ?? entry.displayName;
  if (discovery.definition) {
    append(api, 'a', label).href = discovery.definition;
  } else {
    append(api, 'code', label);
  }
  const legacy = (discovery.legacyNames ?? []).find((name) => normalize(name) === query);
  if (legacy && normalize(entry.canonicalName) !== query) {
    append(api, 'small', `互換名 ${legacy} の移行先 ${entry.displayName}`);
  }
  for (const related of discovery.related ?? []) {
    const name = names.get(related) ?? related;
    append(api, 'a', name).href = `#search=${encodeURIComponent(name)}`;
  }
  const usage = append(row, 'td', '');
  if (discovery.package) append(usage, 'small', `必要な依存 ${discovery.package}`);
  if (discovery.use) append(usage, 'code', discovery.use);
  if (discovery.dependencyAlias) {
    append(usage, 'small', `package(${discovery.dependencyAlias}) は依存ロックで選んだ別名に置き換えます。`);
  }
  const status = statuses[entry.availability?.[target.value]] ?? '情報なし';
  append(row, 'td', status);
  return row;
}

try {
  const data = JSON.parse(document.querySelector('#api-reference-data').textContent);
  const requestedTarget = new URLSearchParams(location.search).get('target');
  if (Array.from(target.options).some((option) => option.value === requestedTarget)) {
    target.value = requestedTarget;
  }
  const names = new Map(data.entries.map((entry) => [entry.canonicalName, entry.sourcePath ?? entry.displayName]));
  const render = () => {
    const query = normalize(input.value);
    const rows = data.entries.flatMap((entry) => {
      const score = matches(entry, query);
      return score === null ? [] : [{ entry, score }];
    }).sort((left, right) => left.score - right.score);
    count.textContent = `${rows.length} / ${data.counts.searchableApis}`;
    body.replaceChildren(...rows.slice(0, 500).map(({ entry }) => appendResult(entry, query, names)));
  };
  const followLink = () => {
    const hash = location.hash;
    if (hash.startsWith('#search=')) input.value = decodeURIComponent(hash.slice(8));
    render();
  };
  input.addEventListener('input', render);
  target.addEventListener('change', render);
  window.addEventListener('hashchange', followLink);
  followLink();
} catch (error) {
  count.textContent = `表示データの読み込みに失敗しました ${error.message}`;
}
