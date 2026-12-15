# std.parse の公開宣言と実行試験

## 公開宣言

[declarations.json](declarations.json) は現行の契約を正準キーの順に並べた一覧である。型と構築子は宣言、値は型パラメーター、引数、戻り値、効果、所有権を含む署名と型スキームを保持する。生成元は [契約と担当箇所](../README.md)を参照する。実行方式や過去の確認結果はこの一覧から推測しない。

移設時点の宣言は型 41、構築子 19、値 215 である。値のうち 213 件には明示的な署名があり、`parse_all` と `parse_prefix` はフロントエンドが独自の型スキームを提供する。

## 実行試験

[操作と実行試験の対応表](surface-fixture-matrix.csv)は、試験で確認した範囲を表す。実装から列挙できる操作が増えたときも、自動的に確認済みにはしない。

リポジトリのルートで `cargo xtask parse-evidence check` を実行する。[対象操作](evidence-surfaces.csv)、[試験と根拠](fixture-catalog.csv)、[操作ごとの結果](fixture-operations.csv)を読み、入力の所在と対応の重複、未使用の試験、証跡のない操作を調べてから公開宣言と実行試験の表をそれぞれバイト単位で比較する。入力の順はそのまま公開表に反映する。

移設時の実行記録と現行の値は 206 キーが一致する。記録だけにある旧名 3 件と現行の宣言だけにある 9 件は、同一の試験で確認できるまで別々に扱う。

初回の対象は183操作で、ストリーム、型付きトークン、バイナリ処理で26操作が追加された。移設時は209操作、91試験、491組、エンジン別に969件の記録がある。[用例](../tests/fixtures/)と[判定時の資料](../tests/evidence/)は区別する。後者にある `.sh.txt` と `.md.txt` は判定当時の手順と記録を保存した資料である。

対応を広げるときは、MIR と AOT で用例を実行し、結果と確認手順を記録する。入力を更新して `cargo xtask parse-evidence generate` を実行し、表の差分を確認する。続けて `cargo test --locked --manifest-path compiler/contracts/Cargo.toml --lib -- std_parse_availability` で CLI、LSP、リファレンス、ガイドの共通の判定を照合する。
