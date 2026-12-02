# ScriptSaber

**セイバーはテキスト一本。仕様は公開。実装はオープンソース。制作方法は自由。**

ScriptSaber は、Beat Saber のカスタムセイバーを **自己完結した単一のプレーンテキストファイル（`.scriptsaber`）** として記述・配布・利用するための、オープンな記述言語と PC 版 Beat Saber 向け Mod を開発するプロジェクトです。

PC Mod は開発中で、現行作例は Windows x64 の Beat Saber 1.40.8 のソロプレイで利用できます。言語の正式仕様は今後確定します。Studio Web では四つの内蔵作例や自分の本文を補完・診断付きで編集し、左右の形状を確認できます。AI には検証済み作例付きの相談文と 3D プレビュー PNG を渡せます。回答を貼り付けて適用し、制作セッションを TOML で共有できます。CLI からは操作ごとの形状を PNG に出力できます。[Studio Web の使い方と公開手順](docs/studio-web.md)

## 特徴

- **単一テキストで完結。** ソーステキストそのものを配布します。セイバーの制作はテキストエディターなど任意のツールで行えます。
- **形状・材質・動きに応じた色。** 角柱・円柱・輪郭の押し出しを組み合わせ、部品ごとに材質を設定できます。縞やシード付きノイズを描画し、左右それぞれのセイバーの速度で部品とトレイルの色を更新できます。トレイルは静的なグラデーションにも対応します。
- **再利用できる Rust コア。** `scriptsaber-core` が構文の解釈、メッシュ生成、フレーム評価を担当します。C# の PC Mod は Windows DLL を呼び出し、結果を Unity の描画に反映します。
- **外観の差し替え。** 当たり判定やスコア計算、コントローラー追跡は Beat Saber が担当します。

## 公開製品・再利用部品

| 構成 | 役割 |
| --- | --- |
| [`scriptsaber-core`](src/lib.rs) | PC Mod と Studio が共通で使う Rust の言語処理系。 |
| [PC 版 Mod](mod/ScriptSaber) | Windows x64 の Beat Saber 1.40.8 のソロプレイでセイバーの外観を置き換える。 [ビルドと導入](docs/pc-mod.md) |
| [公式 Studio](tools/Studio) | 共通の `studio-engine` を使う制作ツール。Web 版、直接保存できる Windows ローカル版、単体 CLI を利用できる。 [Web 版](docs/studio-web.md) · [Windows 版](docs/studio-desktop.md) · [CLI](docs/studio-cli.md) |
| [仕様・文書](docs) と [公式作例](examples) | 使い方とビルド手順を案内し、現行の形状・表面・色・発光を再現する規則を記録する。 [描画・形状の再現契約](docs/rendering-contract.md) |

## 開発・検証・ビルド補助ツール

| 構成 | 役割 |
| --- | --- |
| [ai.ps1](tools/ai.ps1) | 作業モデルに委任する CLI。 [使い方](#作業モデルへの委任) |
| [TestHarness](tools/TestHarness) | Beat Saber の FPFC ソロプレイで PC Mod を計測し、ゲーム画面を取得する。 [検証手順](docs/test-harness.md) |
| [WebHarness](tools/Studio/web/harness) | Studio Web の本番用静的ビルドを実ブラウザーで操作・計測する。 [検証手順](docs/studio-web.md#webharness-で検証する) |
| [InteropSmoke](mod/InteropSmoke) | Windows のネイティブ DLL と C# の接続を検証する。 [検証手順](docs/windows-interop.md) |
| Rust テスト | コアの言語処理と Studio の編集・セッション・描画シーンを検証する。 [コアの統合テスト](tests) · [Studio のテスト手順](docs/studio-cli.md#テスト) |
| [シェーダービルド用ツール](tools/BuildShaderBundle.ps1) | Unity Editor で PC Mod が使うシェーダーを 1 つのバンドルへビルドする。 [ビルド手順](docs/pc-mod.md) |

[検証コマンドの一覧](docs/commands.md) · [公開・配布と互換性保証の範囲](docs/development-roadmap.md#公開製品と開発検証用コードの境界)

## 作業モデルへの委任

リポジトリのルートから PowerShell で `tools/ai.ps1` を実行します。既定のバックエンドは Codex です。Codex 自身の委任には、組み込みのサブエージェントを直接呼び出します。

使うバックエンドの CLI を PowerShell から起動できるようにして、認証を済ませてください。実行ファイルのパスを指定するときは、`-Codex` または `-Opencode` を使います。

```powershell
.\tools\ai.ps1 -ReadOnly "<調査・計画の指示>"
.\tools\ai.ps1 "<合意済みの実装指示>"
.\tools\ai.ps1 -ReadOnly -Model gpt-6.2-sol -Effort high "<レビューの指示>"
.\tools\ai.ps1 -File "<指示ファイル>"
.\tools\ai.ps1 -Session "<セッション ID>" "<続きの指示>"
.\tools\ai.ps1 -Backend OpenCode -ReadOnly "<調査の指示>"
```

- 通常は書き込みとテスト実行が可能です。`-ReadOnly` は読み取り専用の調査・計画に使います。
- Windows では Codex に `windows.sandbox="unelevated"` を渡します。サンドボックスの方式が未設定だと、Codex は `workspace-write` を指定しても読み取り専用で動き、シェルコマンドも拒否するためです。
- Codex は通常 `gpt-6.2-sol` / `low`、`-ReadOnly` では `gpt-6-luna` / `max` を使います。`-Model` と `-Effort` でモデルと推論レベルをそれぞれ上書きできます。
- `-Backend OpenCode` は OpenRouter の `openrouter/deepseek/deepseek-v4.1-flash-1017` / `high` に固定され、`-Model` と `-Effort` は指定できません。[OpenCode の設定](tools/ai-opencode.jsonc)
- 指示は位置引数または `-File` のどちらかで渡します。`-Timeout` は待機時間を秒で指定します（既定は 600 秒）。`-Session` には使用するバックエンドが発行したセッション ID を渡します。

上位モデルは返答の根拠を確認し、実装は差分と検証結果を確認して受け入れてください。

## 動作する記述例

左右のセイバーを緑色の角柱にする、現行実装の作例の `blade` ブロックです。柄は含みません。[サンプルファイル](examples/blade-and-grip.scriptsaber)

```text
blade {
    let body = box(52mm, 32mm, 700mm).move(z = 350mm).color(#40C080).emission(1.5)
}
```

## ドキュメント

- [PC 版 Mod のビルド・インストール手順](docs/pc-mod.md)
- [ScriptSaber Studio の完成像](docs/studio-vision.md)
- [ScriptSaber Studio Web のビルド・使い方・実ブラウザー検証](docs/studio-web.md)
- [ScriptSaber Studio Windows ローカル版のビルド・保存・検証](docs/studio-desktop.md)
- [ScriptSaber Studio CLI の内蔵作例、シーン描画と AI 協調](docs/studio-cli.md)
- [PC 版 Mod で角柱の色と発光を指定する](docs/pc-mod.md#角柱の色と発光)
- [刃と柄に個別の形状・材質を指定する](docs/pc-mod.md#刃と柄を組み合わせる) · [2 部品の DSL サンプル](examples/blade-and-grip.scriptsaber)
- [Etched Saber の先細りの刃を作る](docs/pc-mod.md#輪郭を押し出して先細りの刃を作る) · [動作する刃の作例](examples/etched-blade.scriptsaber)
- [Etched Saber の部品を組み合わせる](docs/pc-mod.md#名前付きの部品を組み合わせる) · [動作する全体作例](examples/etched-saber.scriptsaber)
- [Etched Saber のリブと刃本体の色を左右の速度で変える](docs/pc-mod.md#左右の速度でリブの色を更新する) · [動作する全体作例](examples/etched-saber.scriptsaber)
- [Etched Saber の模様と MatCap を組み合わせる](docs/pc-mod.md#模様と-matcap-を組み合わせる) · [動作する全体作例](examples/etched-saber.scriptsaber)

## 今後の予定

Windows ローカル版では、専用ウィンドウでファイルを編集して直接保存でき、CLI からも同じセッションを操作できます。GitHub Pages の公開先での動作確認は初回デプロイ後に行います。第三者向け API は PC Mod と Studio の仕様が定まってから整備します。[Windows 版のライブ操作](docs/studio-desktop.md#開いているウィンドウを-cli-から操作する) · [開発ロードマップ](docs/development-roadmap.md)

## ライセンス

[MIT License](LICENSE)
