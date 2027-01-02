# 共通 C ライブラリの反映台帳

## 2026年12月16日　14件の取り込み元を reml-lang/native に統合

[Reml の基準コミット](https://github.com/reml-lang/reml/commit/e6e40c2bbc6352beba48ca2345316a5652bc7933) は `e6e40c2bbc6352beba48ca2345316a5652bc7933`。[native の採用版](https://github.com/reml-lang/native/tree/16f0cbcaa8e75bb9d365e9470630461984b509f5/libraries) から14件を取り込んだ。各ディレクトリとツリー ID は[登録情報](../sources.toml)の `path` と `tree` に記録した。以後は[変更の反映手順](../README.md#変更を反映する)に従い、汎用部分を共通リポジトリに戻す。

- 公開版を認証なしで取得し、全14件のツリーが検証した版と一致することを確認した。コピーの変更はライセンスと README に限られ、実装、ヘッダー、ビルド設定、試験に差分はない。
- libimebridge を含む14件の自作部分は [MIT](../libraries/libimebridge/LICENSE-MIT) または [Apache-2.0](../libraries/libimebridge/LICENSE-APACHE) を選べる。各ライブラリに同じ許諾と本文を同梱した。第三者の条件は従来どおり。
- libcocoa の全体取り込みと Reskia の部分取り込みは取得元・基準版・範囲ともに維持した。下記の個別リポジトリ、許諾、試験結果は当時の記録。

旧14件と実装が一致し、各ライブラリを単独で利用できる版を選んだ。[取り込み PR #1](https://github.com/reml-lang/reml/pull/1) の[マージ版](https://github.com/reml-lang/reml/commit/8e527af8523c03f2de3808880457fd4e879113a3)を認証なしで再取得し、macOS arm64 で次を確認した。

- 本体だけの照合と取り込み元を指定した照合で各16件が一致。上記の基準コミットから出力したパッチは16件とも空だった。
- 公開された14件の単体58試験、インストール後の利用例13試験、一括構成41試験が通った。
- [通常版の回帰試験](../tests/README.md)で実窓の描画・入力、置換保存後のファイル監視、IDE 18試験、Rust の GUI 43試験とフロントエンド13試験が通った。IDE の画像8枚は切り替え前と一致した。
- [音声の統合試験](../tests/audio/README.md)7件とローカルの音声検査が通った。既定で無効の LLVM AOT 試験と Linux・Windows 上での実行は対象外。

## 2026年12月15日　Reml に同梱する版のライセンス

権利者の指定により、次の13件のうち Reml が権利を持つ部分を[本体と同じ条件](../../../LICENSE)で提供する。利用者は [MIT](../../../LICENSE-MIT) または [Apache-2.0](../../../LICENSE-APACHE) を選べる。[登録情報](../sources.toml)の `license` に同梱版の条件を記載した。

- 以前に個別の同梱許諾を受けた7件は `libwindowhost`、`libuisurface`、`libatomicwrite`、`libfiledialogbridge`、`libuicomponents`、`libpathwatch`、`libaccessibilitybridge`。
- Reml から独立した6件は `libaudiohost`、`libaudiomix`、`libgpusurface`、`libdraw`、`libtextlayout`、`libgamehost`。

以下の `NOASSERTION` は取り込み当時の記録。各取り込み元のリビジョンとツリーは維持し、外部リポジトリの許諾や第三者の条件は変更しない。libcocoa、libimebridge、Reskia の[個別の表示](../../../THIRD_PARTY_LICENSES.md)も維持する。

<a name="audio-20261215"></a>
## 2026年12月15日　音声機器ホストとミキサーの独立

Reml の `62e005817d4bb99cb5319c4eb7ee94b907176473` から、同階層に独立した Git リポジトリを作成した。両方とも履歴は初版の1件。各 `Reml-Commit` に出所を残した。

12時33分 JST に GitHub の [libaudiohost](https://github.com/dolphilia/libaudiohost/commit/24b4a97ebb1545e124691bafc2ac0b7de9a1cfab) と [libaudiomix](https://github.com/dolphilia/libaudiomix/commit/acd34b1ef9d53f7a462d44e509ea1035e2d5493a) の `main` が各ローカルの `main` と一致し、両ツリーが Reml 内のコピーと一致することを確認した。[登録情報](../sources.toml)の取り込み元を GitHub に更新した。基準コミットとツリーに変更はない。

| 対象 | 基準コミット | ツリー | ファイル数 | 単独試験 |
| --- | --- | --- | ---: | --- |
| [libaudiohost](../libraries/libaudiohost/README.md) | `24b4a97ebb1545e124691bafc2ac0b7de9a1cfab` | `7f846acbb77a2ec307e270dbe27079223677b90e` | 7 | 無音出力、仮想入出力と寿命 |
| [libaudiomix](../libraries/libaudiomix/README.md) | `acd34b1ef9d53f7a462d44e509ea1035e2d5493a` | `07dc5c322f9abe30df506418f5ff709d30f72647` | 9 | WAV とミキサー |

macOS arm64 で Reml 側と独立先の各2試験、[共通ビルド](../tests/audio/README.md)の7試験に成功。両ライブラリ本体は一般向け利用条件を指定していない。過去の個別許諾を適用しない。外部入力の miniaudio 0.11.26 は MIT-0 を選択し、ヘッダーと利用条件の SHA-256 を照合する。旧 libgamehost に変更はない。

<a name="independent-20261215"></a>
## 2026年12月15日　内部開発から4件を独立

Reml の `076e2fe8` から対象ディレクトリの履歴を切り出し、Reml と同じ階層の `../<ライブラリ名>` に独立した Git リポジトリを作成した。各コミットの `Reml-Commit` に元のコミット ID を記録した。libdraw と libtextlayout は `tools/ide/native/lib/` にあった時期も含む。移動だけで内容の変わらない履歴は重複して記録していない。

| ライブラリ | 引き継いだ履歴 | 切り出し直後 | 独立先の基準版 | ファイル数 | 単独試験 |
| --- | ---: | --- | --- | ---: | --- |
| [libdraw](../libraries/libdraw/README.md) | 6 | `36192209` | `b6b14480` | 8 | RGBA 画素と行末の余白 |
| [libtextlayout](../libraries/libtextlayout/README.md) | 7 | `0e3d514c` | `74d7c884` | 10 | 結合文字のカーソル移動 |
| [libgamehost](../libraries/libgamehost/README.md) | 5 | `54b8e00f` | `4faecba5` | 11 | PCM 波形と不正な長さ |
| [libgpusurface](../libraries/libgpusurface/README.md) | 5 | `559d33a3` | `0f1b8b73` | 9 | EGL 描画先の管理 |

独立用のビルド設定・試験・文書を加えた Reml 側の基準は4件とも `bfe9e7ab`。各リポジトリのルート全体が Reml 内のコピーと一致し、[差分の出力](../README.md#変更を反映する)は4件とも空。07時27分 JST に GitHub の `main`、ローカルの `main`、[登録情報](../sources.toml)の一致を確認した。取り込み元を指定した検査は既存10件を含む全14件で成功した。

4件は Reml の既存コードに由来し、独立に伴う新しいライセンス指定は行っていない。一般向けの利用条件は `NOASSERTION` とし、下記7件の個別許諾には含めない。

### 独立後の検証

macOS arm64 で独立先を直接ビルドし、表の4試験に成功した。Reml 側のコピーでは仮想ゲームパッド、実窓 GPU、EGL の結合試験3件と Rust の `std_gui::` 42件が成功した。

軽量 IDE は18件中17件成功。`ide_game_preview` の右キー試験は独立前の実行ファイルでも同じ条件で失敗した。診断用ビルドでは起動直後と2秒待機後の両方で `app->focused` が偽のまま、ゲームペインにフォーカスが移らなかった。実窓がフォーカスを取得できる環境での再確認が残る。

<a name="sync-20261215"></a>
## 2026年12月15日　5件の main への統合と同期確認

07時10分49秒 JST に作業開始。提案13件を元の各ローカル `main` に早送りで統合し、[基準版](../sources.toml)を更新した。提案ブランチは保持した。表の Reml 欄は取り込み対象を最後に変更したコミットを示す。

| 対象 | 変更番号 | 元の main | Reml | 照合ファイル数 |
| --- | --- | --- | --- | ---: |
| [libcocoa](libcocoa.md) | CO-001 | `2148a91b` | `4dba94cd` | 249 |
| [libwindowhost](libwindowhost.md) | WH-001〜WH-009 | `6a28e78e` | `3b14bbcd` | 30 |
| [libimebridge](libimebridge.md) | IME-001 | `cd2649a8` | `e1265c3f` | 62 |
| [libuicomponents](libuicomponents.md) | UIC-001 | `2cb45d45` | `50587e7f` | 26 |
| [Reskia](../../vendor/skia/sync.md) | RS-001 | `579b026e` | `644a520e` | 8 |

統合版を別の場所に展開し、4件のルート全体と Reskia の取り込み範囲、計375ファイルのパス・モード・内容が Reml と一致することを確認した。5件の `local_tree` を外し、Reskia は全体の `tree` と対象の `subset_tree` を更新した。[照合手順](../README.md#基準版の確認)の両方で、変更のなかった5件を含む全10件が一致した。Reml の `4290d397` を起点とする `native-sources patch` は5件とも空。未反映の差分はない。

07時19分 JST に各リポジトリで `git ls-remote origin refs/heads/main` を実行した。Reskia を含む5件すべてで GitHub の `main`、ローカルの `main`、Reml の `revision` が一致した。

### macOS arm64 での回帰試験

- CTest は libcocoa 55件、libwindowhost 4件、libimebridge 4件、libuicomponents 12件が成功。Reskia を再構成・ビルドし、ANGLE と Metal の描画試験、共通基盤の結合試験3件も成功した。
- Reml は `std_gui::` 42件、`gui_frame_gpu`、`gui_events` が成功。実窓は `REML_TEST_GUI_PAINT_ONLY=1` で描画を確認した。
- 軽量 IDE は Release 構成で `IDE_GAME_PREVIEW=ON`、`IDE_REML_HIGHLIGHT=OFF` とし、全18件が成功。初回に失敗した LSP は共有ライブラリの検索先を指定して再試験した。ゲームペインの右キー入力は同じバイナリで単独・全体の再試験とも成功したが、初回の失敗原因は未特定。



## 2026年12月14日　初回取り込み

[基準版と取り込み元](../sources.toml) の8件は `b6576dcb0c33167101f21993f9217d938e0822ef` で元のルート全体を取り込んだ。全427ファイル、除外なし。以後の変更は [WH-001〜WH-009](libwindowhost.md)、[IME-001](libimebridge.md)、[CO-001](libcocoa.md)、[UIC-001](libuicomponents.md) を参照。ライブラリの単体試験は macOS arm64 上の CTest で実行した。

| ライブラリ | 通過件数 | 利用条件の確認 |
| --- | ---: | --- |
| libcocoa | 55 | [MIT](../libraries/libcocoa/LICENSE) |
| libwindowhost | 4 | 個別に同梱許諾済み |
| libuisurface | 2 | 個別に同梱許諾済み |
| libimebridge | 4 | [0BSD](https://github.com/reml-lang/reml/blob/b1e3d173f4647769669a4de22d68ce7c13ed1981/libraries/native/libraries/libimebridge/LICENSE) |
| libatomicwrite | 21 | 個別に同梱許諾済み |
| libfiledialogbridge | 4 | 個別に同梱許諾済み |
| libuicomponents | 11 | 個別に同梱許諾済み |
| libpathwatch | 1 | 個別に同梱許諾済み |

`NOASSERTION` は対象版にライセンスの明記を確認できなかったことを表す。2026年12月14日、権利管理者である利用者が、libwindowhost、libuisurface、libatomicwrite、libfiledialogbridge、libuicomponents、libpathwatch の6件について、このリポジトリへの取り込みと Reml・軽量 IDE への同梱配布を許諾した。独立したライブラリの一般向けライセンスや第三者の依存物にはこの許諾を適用しない。ローカルの元リポジトリへの反映と、外部への公開を区別する。GitHub への送信は行っていない。

## 2026年12月14日　支援技術への公開

権利管理者である利用者が、上記6件とは別に [libaccessibilitybridge](../libraries/libaccessibilitybridge/README.md) 本体の Reml・軽量 IDE への取り込みと同梱配布を許諾した。対象は `a9c6bee08e68f3cdd0e047d77f15844cfaea0e82` の全24ファイル。一般向けの利用条件は未指定。`NOASSERTION` として記録する。

[AccessKit C の固定条件](../libraries/libaccessibilitybridge/cmake/accesskit-pin.cmake) は macOS・Windows で 0.23.0、Linux で 0.23.2。AccessKit 本体、ヘッダー、バイナリは取り込みに含めていない。別途 G7.2 で依存物と表示義務を確認する。検証版の構成 に同梱した表示と未確認項目を記録した。

## Reskia の部分取り込み

[RS-001](../../vendor/skia/sync.md) は Linux の文字描画で必要な C API とそのビルドに関わるファイルだけを取り込む。Skia 本体と外部依存物の取得・構築は分けて行う。

## 今後の変更

個別の変更が生じたら 反映手順 に沿ってファイルを追加する。
