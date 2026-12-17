**Beat Saber プレイヤー・セイバー制作者の方へ**\
[Web Studio・ダウンロード](https://lio784916-dev.github.io/ScriptSaber/) · [導入・使い方ガイド](https://lio784916-dev.github.io/ScriptSaber/guide.html) からご利用ください。

# ScriptSaber 開発ガイド

## 概要とアーキテクチャ

ScriptSaber は、Beat Saber のカスタムセイバーを単一の UTF-8 テキストファイル（`.scriptsaber`）で記述する言語と、その実行・編集環境です。PC Mod、Windows アプリ、Web Studio は、同じ Rust ランタイムを C ABI 経由で利用します。

### 公開製品・再利用部品

| 構成 | 責務 |
| --- | --- |
| [`crates/abi`](crates/abi)（`scriptsaber-abi`） | C ABI の型・定数・関数シグネチャと C・C#・JS 宣言の生成元 |
| [`crates/model`](crates/model)（`scriptsaber-model`） | セイバーの定義、言語カタログ、フレームプログラムと入出力の共有データ契約 |
| [`crates/geometry`](crates/geometry)（`scriptsaber-geometry`） | メッシュ生成・変換、押し出し、回転体、トレイル断面生成 |
| [`crates/frame`](crates/frame)（`scriptsaber-frame`） | `.onFrame` の実行時評価、曲とパーツのイベント履歴 |
| [`crates/lang`](crates/lang)（`scriptsaber-lang`） | DSL の構文解析、診断、静的評価、フレームプログラムのコンパイル |
| [`crates/analysis`](crates/analysis)（`scriptsaber-analysis`） | 編集中の文書解析、診断の回復、補完 |
| [`crates/ui`](crates/ui)（`scriptsaber-ui`） | 2D UI のレイアウト、ヒット判定、メッシュ、フォントアトラス、テキスト編集部品 |
| [`crates/authoring`](crates/authoring)（`scriptsaber-authoring`） | 作品カタログ、調整版、画面なしの編集・評価セッション |
| [`crates/preview`](crates/preview)（`scriptsaber-preview`） | Viewer と Studio が共有するシーン配置、カメラ、描画データの生成 |
| [`crates/views`](crates/views)（`scriptsaber-views`） | 画面の表示データ、操作型、ホスト別のペインレイアウト |
| [`crates/studio`](crates/studio)（`scriptsaber-studio`） | ソース編集・診断・補完、形状ステップ、Studio プレビュー、AI コマンド |
| [`crates/app`](crates/app)（`scriptsaber-app`） | ホスト入出力、Viewer と UI の合成、Studio のホスト側の制御 |
| [`crates/ffi`](crates/ffi)（`scriptsaber`） | ホスト向けの単一の C ABI。Windows DLL と WebAssembly を生成 |
| [`mod/ScriptSaber`](mod/ScriptSaber) | Beat Saber 1.40.8・1.39.1・1.34.2・1.29.1（Windows x64、[版プロファイル](mod/GameVersions.props)）と Unity の入力・描画、ソロプレイ中の外観反映 |
| [`hosts/desktop`](hosts/desktop) | Windows の入出力、Direct3D 11 描画、CLI によるライブ操作とバッチ実行 |
| [`hosts/web`](hosts/web) | ブラウザーの入出力、WebGL2 描画、静的配布ページ |

## ディレクトリ構成

```text
crates/
├── abi/                    C ABI の契約と宣言生成
├── model/                  処理系とアプリの共有データ契約
├── geometry/               メッシュとトレイル断面の生成
├── frame/                  フレーム評価とイベント履歴
├── lang/                   構文解析、静的評価、フレームコンパイル
├── analysis/               編集中の文書解析と補完
├── ui/                     2D UI キット
├── authoring/              作品カタログと編集・評価セッション
├── preview/                シーン配置とプレビューの描画データ
├── views/                  表示データとペインレイアウト
├── studio/                 ソース編集・形状ステップ・プレビューと AI コマンド
├── app/                    ホスト入出力と Viewer・Studio の統合
└── ffi/                    C ABI
hosts/
├── desktop/                Windows ホスト
└── web/                    Web ホストと Chromium 検証
mod/
├── ScriptSaber/             PC Mod
├── ScriptSaber.TestHarness/ 実機検証用 Mod
└── InteropSmoke/            DLL と C# の接続検証
examples/                    内蔵作例
docs/                        ビジョン・タスク・仕様・開発手順
tools/                       ビルド・梱包・検証用スクリプト
```

[Astral Hilt](examples/astral-hilt.scriptsaber) を振ると、軌道に残った星屑が白く変わりながら消えます。

[内蔵作例一覧](examples/) の [Invert](examples/invert.scriptsaber) は、黒い刀身を複製して膨らませ、裏返した背面だけで輪郭を光らせる例です。

## ビルド・テスト・配布

初回と依存更新時は [Rust の準備](docs/guides/commands.md#rust-ワークスペース) を済ませ、リポジトリのルートから実行します。Web のビルドと検証は、Node.js と必要な開発ツールを用意した環境で実行します。

| 対象 | コマンド |
| --- | --- |
| Rust ワークスペース | `cargo test --workspace --offline --locked` |
| Windows アプリ | `powershell -NoProfile -File hosts/desktop/Build.ps1` |
| Web 静的配布物 | `node hosts/web/build.mjs --offline` |
| Web 実ブラウザー検証 | `node hosts/web/tests/run.mjs` |
| リリース梱包・照合 | `./tools/Release.ps1`（既定はドライラン） |
| PC Mod 配布 ZIP | `./tools/PackMod.ps1 -BeatSaberDir <検証用ゲームフォルダー>` |
| 文書リンク | `powershell -NoProfile -File tools/CheckDocLinks.ps1` |

前提ツール、成果物の保存先、実機検証の手順を確認してください。[検証コマンド](docs/guides/commands.md) · [PC Mod のビルド](docs/guides/pc-mod.md) · [TestHarness CLI](docs/guides/test-harness.md)

## ドキュメント一覧

| 分野 | 参照先 |
| --- | --- |
| ルール・計画 | [恒久ルール](AGENTS.md) · [最終ビジョン](docs/vision.md) · [タスク一覧](docs/tasks/README.md) |
| 現行仕様（`docs/spec/`） | [言語仕様](docs/spec/language.md) · [描画の再現契約](docs/spec/rendering-contract.md) · [構成と境界](docs/spec/architecture.md) · [C ABI 契約](docs/spec/abi.md) |
| ホスト開発 | [Windows アプリ](hosts/desktop/README.md) · [Web Studio と GitHub Pages](hosts/web/README.md) |
| 開発・検証手順（`docs/guides/`） | [検証コマンド](docs/guides/commands.md) · [PC Mod のビルド](docs/guides/pc-mod.md) · [TestHarness CLI](docs/guides/test-harness.md) · [リポジトリ診断](docs/guides/repo-diagnosis-guide.md) |

## ライセンス

[MIT License](LICENSE)
