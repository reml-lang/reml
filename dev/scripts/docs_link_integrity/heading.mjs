// 型引数の山括弧と HTML タグを区別する。句読点の前後の空白はそれぞれ
// ハイフンにする。例として「型 / 値」の見出しは「型--値」に対応する。
export function githubSlug(text) {
  return text
    .trim()
    .toLowerCase()
    .replace(/`([^`]+)`/g, (_, code) => code.replace(/[<>]/g, ""))
    .replace(/<[^>]+>/g, "")
    .replace(/!?\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/[`*~]/g, "")
    .replace(/[^\p{L}\p{N}\p{M}\s_-]/gu, "")
    .replace(/ /g, "-");
}
