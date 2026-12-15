// サイトの生成とリンク検査では同じ Git ツリーを参照する。
import { execFileSync } from 'node:child_process';
import path from 'node:path';

export function git(...args) {
  return execFileSync('git', ['-c', 'core.quotepath=false', ...args], {
    encoding: 'utf8', maxBuffer: 1 << 26, stdio: ['ignore', 'pipe', 'pipe'],
  }).trim();
}

export const ROOT = path.resolve('../../..');
let commit = null;
try {
  // 配布用ソースを別のリポジトリ内に展開したとき、親の履歴を使わない。
  if (git('rev-parse', '--show-toplevel') === ROOT) commit = git('rev-parse', '--verify', 'HEAD');
} catch {
  // Git 情報のない配布用ソースと、最初のコミット前にも原稿と作例を読めるようにする。
}
export const REPO = 'https://github.com/' + (process.env.GITHUB_REPOSITORY || 'reml-lang/reml');
export const COMMIT = commit;
export const committed = new Set(COMMIT
  ? git('-C', ROOT, 'ls-tree', '-r', '-t', '--name-only', COMMIT).split('\n')
  : []);

/** 旧本線や公開対象外の研究資料へのリンクを除外する。 */
export function isPrivateLink(href) {
  if (/^https:\/\/github\.com\/dolphilia\/reml(?:[/?#]|$)/i.test(href)) return true;
  return href.startsWith(REPO + '/')
    && /^(?:blob|tree|raw)\/[^/]+\/docs\/(?:plans|notes|character)\//i.test(href.slice(REPO.length + 1));
}
