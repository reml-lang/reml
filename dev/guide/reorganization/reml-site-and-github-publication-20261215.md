# Reml 公式サイトの公開先と GitHub リポジトリの所有者

2026年12月16日更新。Reml 専用の GitHub 組織に新しい開発本線を作る。ソースの公開後に公式サイトを公開する。配信先の候補は Cloudflare Workers Static Assets。ドメインとバイナリの配布時期は未定。

| 利用者がしたいこと | 案内する場所 | 管理する内容 |
| --- | --- | --- |
| Reml を知る、試す、仕様を読む | Reml 専用ドメインの `/` | `docs/site/generator/dist/` の静的ファイルだけ |
| 実装や原稿を読む | `reml-lang/reml` | 処理系、試験、`docs/`、`docs/site/generator/`。Issues は無効。PR の作成は[共同作業者のみ](../../../CONTRIBUTING.ja.md) |
| 特定の版を入手する | 同リポジトリの [GitHub Releases](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases) | 配布を始めた時点で、タグごとのバイナリ、チェックサム、変更点 |
| 過去の実験や移行元を調べる | [移行元の記録](../../../docs/migration/README.md) | 非公開のまま保管。通常の導入には不要にする |

## リポジトリの所有者をどう選ぶか

**個人所有の利点は、今の URL と設定を変えずに公開できること。** 一つのリポジトリを今後も本人の作品として見せたいなら、個人所有とプロフィールへの固定表示で足りる。

将来はプラグインの登録窓口も想定している。公開当初から Reml 名義の入口があると、公式の実装や配布元を識別しやすい。組織は無料プランで管理者一人から始め、当初のリポジトリは `reml` 一つでよい。日々のログイン、コミット、PR には各開発者のアカウントを使える。新しく管理するのは主に組織の権限、アプリの承認、課金設定になる。[GitHub の組織と個人アカウント](https://docs.github.com/en/organizations/collaborating-with-groups-in-organizations/about-organizations)

CI の費用を左右するのは公開範囲とランナーの種類。個人でも組織でも、公開リポジトリでは GitHub ホストの標準ランナーの実行が無料になる。非公開のまま組織へ移すと、組織のプランの利用枠が適用される。大型ランナーは公開後も課金対象で、同時実行数にも上限がある。[Actions の課金](https://docs.github.com/en/billing/concepts/product-billing/github-actions)・[実行上限](https://docs.github.com/en/actions/reference/limits)

仕様、実装、サイトを同じ PR で確認できる構成を維持する。旧リポジトリは非公開で保存し、新しい開発本線との同期は行わない。

## サイトをどこで配信するか

[現在のサイト](../../../docs/site/generator/README.md)は Astro で生成した静的 HTML。12月15日の既存出力は全137ファイル、約6.85 MB で、[GitHub Pages の公開サイズ上限](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits)にも十分収まる。選択の決め手は URL と日々の運用になる。

| 観点 | GitHub Pages | Cloudflare Workers Static Assets |
| --- | --- | --- |
| 現在の URL 設計 | プロジェクトの標準 URL は `/<リポジトリ名>/`。プロジェクト専用の独自ドメインを設定すれば `/` で配信できる | 専用ホストの `/` に生成物を置ける。リポジトリ名とサイトの URL を別々に決められる |
| 非公開の準備期間 | GitHub Free では公開リポジトリが対象。非公開リポジトリから配信できるプランでも、通常はサイト自体が一般公開される | 手元で生成したファイルだけを送れる。プレビュー URL は既定で公開されるので、限定共有には Cloudflare Access を使う |
| 公開後の運用 | GitHub Actions から同じサービス内で公開できる。外部のデプロイ権限を持たせずに済む | GitHub Actions から配信する場合は Cloudflare 側の認証設定が増える |

GitHub の条件は [Pages の種類と利用プラン](https://docs.github.com/en/pages/getting-started-with-github-pages/what-is-github-pages)、[プロジェクト固有のドメイン](https://docs.github.com/en/pages/configuring-a-custom-domain-for-your-github-pages-site/about-custom-domains-and-github-pages)、[公開範囲の注意](https://docs.github.com/en/pages/getting-started-with-github-pages/creating-a-github-pages-site)を参照。Cloudflare の条件は [静的ファイルの配信](https://developers.cloudflare.com/workers/static-assets/get-started/)と[プレビューの公開範囲](https://developers.cloudflare.com/workers/previews/get-started/)を参照。

専用ドメインを使えば、どちらでも現行の URL を保てる。今回はプラグイン索引の配信にも Workers Static Assets を選んでいるため、Cloudflare を推す。サイトと索引のデプロイ先と権限は分け、それぞれ独立して更新できるようにする。

Cloudflare は Pages を継続しつつ、[新規サイトには Workers Static Assets を推奨](https://developers.cloudflare.com/workers/best-practices/#use-workers-static-assets-for-new-projects)している。Reml の静的サイトにサーバー側の Worker コードは不要で、[静的ファイルへのリクエストは無料](https://developers.cloudflare.com/workers/static-assets/billing-and-limitations/)である。

GitHub 内での管理を最優先するなら **GitHub Pages とプロジェクト専用ドメイン**を選ぶ。標準の `/reml/` に載せる場合は、[本文の URL 生成](../../../docs/site/generator/src/lib/docs.mjs)、[共通ナビゲーションやアイコン](../../../docs/site/generator/src/layouts/Base.astro)、リンク検査を含めてパスの対応が要る。組織へ移すだけではプロジェクトの標準 URL に付く `/reml/` は消えない。

## 公開の順序

1. **公開対象を確定する。** ソースから試せる開発版を対象に、[本体だけでの再現手順](reproduce.md)で macOS arm64 の MIR 実行を確認する。Linux は今回未検証。バイナリ配布は別途判断する。[ライセンス](../../../LICENSE)、第三者の表示と[既知の課題](open-issues.md)を確認する。
2. **初期コミットを検証する。** 隔離した複製で、確認済みの Git ツリーから親のないコミットを一つ作る。空のローカルリポジトリから取得し直し、ツリーの一致と旧履歴が含まれないことを確認する。
3. **組織に空の非公開リポジトリを作る。** 検証済みの初期コミットを `main` にだけ登録する。旧ブランチ、タグ、Issue、PR、実行ログは引き継がない。再取得し、権限、ログ、導入手順、原稿とサイトのリンクを検査する。旧 URL の転送には依存しない。
4. **公開直後に報告窓口を開設する。** 保守担当者が公開を承認したら、公開直後に GitHub の非公開報告を有効化する。受信と返信を確認してから[案内](../../../SECURITY.ja.md)を更新する。未確認の間は受付中と表示しない。
5. **本線を切り替える。** 未ログインで取得と導入を確認してからサイトを配信する。旧本線の未反映作業を確認し、非公開のまま保管する。

## サイト公開前に試すこと

[サイトの原稿参照先](../../../docs/site/generator/src/lib/repository.mjs)と取得手順は公開前に `reml-lang/reml` と照合する。新しい初期コミットでは全原稿の更新日を省略し、以後は変更した原稿にだけ日付を表示する。

- **リンク** — 6ページの計20リンクは Git 管理外の `reports/` を指していた。現在は[例](../../../libraries/std/collections/reference.md)のような検証結果の説明を残してリンクを外し、[生成物の検査](../../../docs/site/generator/scripts/check-dist.mjs)で自リポジトリ宛てのパスを同じコミットの Git ツリーと照合する。
- **ビルド** — [ローカル検査](../../ci/README.md)の後、更新日を取得できるように Git の全履歴がある作業コピーで [サイトの生成手順](../../../docs/site/generator/README.md)を実行する。
- **配信** — PR はビルドと検査までにし、[デプロイ権限を分ける](https://docs.github.com/en/actions/reference/security/secure-use)。検査に通った `main` の生成物だけを [GitHub Actions から Wrangler で配信](https://developers.cloudflare.com/workers/ci-cd/external-cicd/github-actions/)する。設定を `docs/site/generator/` に置く場合は `assets.directory` を `./dist`、`assets.not_found_handling` を `404-page` にする。[末尾スラッシュと 404 の動作](https://developers.cloudflare.com/workers/static-assets/routing/static-site-generation/)に従い、深い階層への直接アクセスと存在しない URL の HTTP 404 を確認する。
