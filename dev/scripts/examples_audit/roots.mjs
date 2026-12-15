// 本文・API・実行試験で検査する入力を、同じ台帳から列挙する。
// 未分類の追加入力も検出できるよう、横断試験のディレクトリは丸ごと走査する。
export function inputRoots(catalog, suiteRoot = "tests/examples/") {
  const prefixes = new Set([suiteRoot]);
  for (const { prefix } of catalog.rules) {
    if (prefix.endsWith("/")) prefixes.add(prefix);
  }
  const roots = [...prefixes];
  return roots.filter((root) => !roots.some((other) => root !== other && root.startsWith(other)));
}
