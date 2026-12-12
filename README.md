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
| [`crates/app`](crates/app)（`scriptsaber-app`） | ホスト入出力、Studio UI、プレビューの配置と描画データの生成 |
| [`crates/ffi`](crates/ffi)（`scriptsaber`） | ホスト向けの単一の C ABI。Windows DLL と WebAssembly を生成 |
| [`mod/ScriptSaber`](mod/ScriptSaber) | Beat Saber 1.40.8（Windows x64）と Unity の入力・描画、ソロプレイ中の外観反映 |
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
├── app/                    共通ランタイムと Studio
└── ffi/                    C ABI
hosts/
├── desktop/                Windows ホスト
└── web/                    Web ホストと Chromium 検証
mod/
├── ScriptSaber/             PC Mod
├── ScriptSaber.TestHarness/ 実機検証用 Mod
└── InteropSmoke/            DLL と C# の接続検証
examples/                    内蔵作例 5 本
docs/                        仕様・設計契約・開発手順
tools/                       ビルド・梱包・検証用スクリプト
```

内蔵作例は [Pro](examples/pro.scriptsaber)、[Astral Hilt](examples/astral-hilt.scriptsaber)、[Crimson Katana](examples/crimson-katana.scriptsaber)、[Moonflower](examples/moonflower.scriptsaber)、[Pulse Reactor](examples/pulse-reactor.scriptsaber) です。

## ビルド・テスト・配布

リポジトリのルートから実行します。Web のビルドと検証は、Windows の開発環境では WSL で実行します。

| 対象 | コマンド |
| --- | --- |
| Rust ワークスペース | `cargo test --workspace --offline --locked` |
| Windows アプリ | `powershell -NoProfile -File hosts/desktop/Build.ps1` |
| Web 静的配布物 | `node hosts/web/build.mjs --offline` |
| Web 実ブラウザー検証 | `node hosts/web/tests/run.mjs` |
| PC Mod 配布 ZIP | `./tools/PackMod.ps1 -BeatSaberDir <検証用ゲームフォルダー>` |
| 文書リンク | `powershell -NoProfile -File tools/CheckDocLinks.ps1` |

前提ツール、成果物の保存先、実機検証の手順を確認してください。[検証コマンド](docs/commands.md) · [PC Mod のビルド](docs/pc-mod.md) · [TestHarness CLI](docs/test-harness.md)

## ドキュメント一覧

| 分野 | 参照先 |
| --- | --- |
| 言語・描画仕様 | [造形 DSL](docs/geometry-dsl.md) · [パーツイベント](docs/part-events.md) · [描画・形状の再現契約](docs/rendering-contract.md) |
| 設計・実装境界 | [統合ランタイム](docs/unified-runtime-architecture.md) · [C ABI](docs/unified-runtime-abi.md) · [Studio の編集・解析](docs/studio-architecture.md) · [Windows DLL と C# の接続](docs/windows-interop.md) |
| ホスト開発 | [Windows アプリ](hosts/desktop/README.md) · [Web Studio と GitHub Pages](hosts/web/README.md) |
| 開発運用 | [開発ロードマップ](docs/development-roadmap.md) · [申し送り](docs/handoff.md) · [リポジトリ診断](docs/repo-diagnosis-guide.md) · [将来構想](docs/future-vision.md) |

## 作業モデルへの委任

親が調査・実装の境界と完了条件を決め、調査の根拠、実装の差分、検証結果を確認します。Codex 内では組み込みサブエージェントを使用します。[エージェント指針](AGENTS.md#委任とモデル選択) · [Codex モデル選択ガイド](docs/codex-model-routing.md)

外部の呼び出し元からは、認証済みの Codex CLI を使う `tools/ai.ps1` を利用できます。調査には `-ReadOnly`、指示ファイルには `-File`、会話の再開には `-Session` を使います。

```powershell
.\tools\ai.ps1 -ReadOnly "<調査の指示>"
.\tools\ai.ps1 -File "<合意済みの実装指示ファイル>"
```

実行記録は Git 管理外の `.local-notes/ai/runs/<試行ID>/` に保存されます。判定の記録には `tools/ai-log.ps1 -Review`、一覧には `-List` を使います。[委任 CLI](tools/ai.ps1) · [実行ログ CLI](tools/ai-log.ps1)

## ライセンス

[MIT License](LICENSE)
