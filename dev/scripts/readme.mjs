// 日本語サイトと検査で、README とサイト直下の原稿に同じ識別子を使う。
import { existsSync } from "node:fs";

const bilingual = /(^|[\\/])(README|docs[\\/]site[\\/][^\\/]+?)(?:\.ja)?\.md$/;

export function sourceKey(file) {
  return file.replace(bilingual, "$1$2.md");
}

export function japaneseSource(file, exists = existsSync) {
  const ja = file.replace(bilingual, "$1$2.ja.md");
  return ja !== file && exists(ja) ? ja : file;
}
