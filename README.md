# ScriptSaber

**セイバーはテキスト一本。仕様は公開。実装はオープンソース。制作方法は自由。**

ScriptSaber は、Beat Saber のカスタムセイバーを **自己完結した単一のプレーンテキストファイル（`.scriptsaber`）** として記述・配布・利用するための、オープンな記述言語と PC 版 Beat Saber 向け Mod を開発するプロジェクトです。

PC Mod の対象は Windows x64 の Beat Saber 1.40.8 の通常ソロプレイです。Web、Windows デスクトップ、PC Mod は、作品選択・調整・ソース編集を共通の Rust ランタイムで動かします。Desktop と Web の作業タブは **Sabers（作品一覧）**、**Adjustments（調整）**、**Events（イベント）**、**Source（ソース）**、**AI** の 5 つです。PC Mod の専用画面は Source までの 4 タブ、Solo は Events までの 3 タブです。[Web 版](hosts/web/README.md) · [Windows 版](hosts/desktop/README.md) · [PC Mod](docs/pc-mod.md)

**Source** でファイル名と本文を編集でき、補完・診断・断面編集を使えます。**Events** では選択中のセイバーが参照する組み込みイベントを試射できます。**AI** の Chat AI では統一コマンドを貼り付けて実行し、結果やプレビュー PNG をクリップボードで受け取ります。Desktop の Agent AI は `ScriptSaber.exe ai-guide` と `live ai` で作業中の作品を操作します。Desktop と Web の **File（ファイル）** メニューから、デバッグ用のセッション TOML をクリップボードで出力・読込できます。[AI とセッション TOML](hosts/desktop/README.md#ai-とセッション-toml)

言語の正式仕様は今後確定します。

## 初めてのセイバーをゲームで使う

1. Web または Windows で **Etched Saber** を選び、右側の **Source（ソース）** を開きます。本文の `bodyRest` を `#36DF5F` に変え、静止した刃が緑になることを確かめます。**Save（保存）** を押すと、Web ではブラウザー内に保存してダウンロードし、Windows では選択中のフォルダーへ保存します。[Web 版の起動](hosts/web/README.md#ビルド) · [ソースの編集操作](hosts/desktop/README.md#ソースを編集する)
2. Windows 版 Beat Saber **1.40.8** に BSIPA、BeatSaberMarkupLanguage（BSML）、ScriptSaber を導入し、保存した `.scriptsaber` をゲームの `UserData/ScriptSaber/` へ置きます。[PC Mod の導入](docs/pc-mod.md)
3. メインメニュー左の Mod 一覧または **Solo** 選曲画面左の **Mods** タブから **ScriptSaber** を開きます。**Sabers（作品一覧）** でファイルを選び、Mod が有効になっていることを確認して曲を始めます。選択は自動保存されます。**Adjustments（調整）** で値を変えると、元作品を保ったまま `adjust` ブロックを含む派生ファイルが保存されます。スライダー左端の **←** で、その項目だけを初期値に戻せます。[ゲーム内の選択と調整](docs/pc-mod.md#ゲーム内でセイバーを選ぶ)

円錐を使う刃先、独自トレイル、曲中イベントによる演出も同じファイルに書けます。[言語リファレンス](docs/pc-mod.md#言語リファレンス)

## 特徴

ソースは先頭 BOM を含む UTF-8 の生バイト数で 65,536 バイト以下です。コア、Studio の各版、PC Mod で共通です。

- **単一テキストで完結。** ソーステキストそのものを配布します。セイバーの制作はテキストエディターなど任意のツールで行えます。
- **形状・材質・動きに応じた色。** 角柱・円柱・円錐・輪郭の押し出しを組み合わせ、部品を移動・回転して材質を設定できます。縞やシード付きノイズを描画し、左右それぞれのセイバーの速度、カット、コンボの情報を使って部品とトレイルの色を更新できます。トレイルは静的なグラデーションにも対応します。
- **再利用できる Rust コア。** `scriptsaber-core` が構文の解釈、メッシュ生成、フレーム評価を担当します。C# の PC Mod は Windows DLL を呼び出し、結果を Unity の描画に反映します。
- **外観の差し替え。** 当たり判定やスコア計算、コントローラー追跡は Beat Saber が担当します。

## 公開製品・再利用部品

| 構成 | 役割 |
| --- | --- |
| [`scriptsaber-core`](src/lib.rs) | PC Mod と Studio が共通で使う Rust の言語処理系。 |
| [PC 版 Mod](mod/ScriptSaber) | Windows x64 の Beat Saber 1.40.8 のソロプレイでセイバーの外観を置き換える。 [ビルドと導入](docs/pc-mod.md) |
| [共通ランタイム](app) | ビューワー・Studio・セイバー評価を担当する。[統合ランタイム C ABI](docs/unified-runtime-abi.md) |
| [Web 版](hosts/web) と [Windows 版](hosts/desktop) | 作品を選び、同じ画面のソースタブで編集する。 Web は WebGL2、Windows は Direct3D 11 で描画する。 |
| [仕様・文書](docs) と [公式作例](examples) | 使い方とビルド手順を案内し、現行の形状・表面・色・発光を再現する規則を記録する。 [描画・形状の再現契約](docs/rendering-contract.md) |

## 開発・検証・ビルド補助ツール

| 構成 | 役割 |
| --- | --- |
| [ai.ps1](tools/ai.ps1) | 作業モデルに委任する CLI。 [使い方](#作業モデルへの委任) |
| [RepoOverview.ps1](tools/RepoOverview.ps1) | 計画・診断向けにツリー・依存・公開 API・FFI 境界・テスト一覧を `target/repo-overview/` へ出力する。 [コマンド](docs/commands.md#文書概観) |
| [TestHarness](tools/TestHarness) | Beat Saber の FPFC ソロプレイで PC Mod を計測し、ゲーム画面を取得する。 [検証手順](docs/test-harness.md) |
| [Web の実ブラウザーテスト](hosts/web/tests) | 本番用の静的ビルドを Chromium で操作して計測する。[検証手順](hosts/web/README.md#chromium-での検証) |
| [InteropSmoke](mod/InteropSmoke) | Windows のネイティブ DLL と C# の接続を検証する。 [検証手順](docs/windows-interop.md) |
| Rust テスト | [コアの言語処理](tests)、[Studio の編集・復元・描画シーン](app/tests)、[統合 ABI](ffi/src/tests.rs) を検証する。 |
| [シェーダービルド用ツール](tools/BuildShaderBundle.ps1) | Unity Editor で PC Mod が使うシェーダーを 1 つのバンドルへビルドする。 [ビルド手順](docs/pc-mod.md) |

[検証コマンドの一覧](docs/commands.md) · [公開・配布と互換性保証の範囲](docs/development-roadmap.md#公開製品と開発検証用コードの境界)

## 作業モデルへの委任

リポジトリのルートから PowerShell で `tools/ai.ps1` を実行します。既定のバックエンドは Codex です。Codex 自身の委任には、組み込みのサブエージェントを直接呼び出します。

使うバックエンドの CLI を PowerShell から起動できるようにして、認証を済ませてください。実行ファイルのパスを指定するときは、`-Codex` または `-Opencode` を使います。

```powershell
.\tools\ai.ps1 -ReadOnly "<調査の指示>"
.\tools\ai.ps1 "<合意済みの実装指示>"
.\tools\ai.ps1 -ReadOnly -Model gpt-6.2-sol -Effort high "<レビューの指示>"
.\tools\ai.ps1 -File "<指示ファイル>"
.\tools\ai.ps1 -Session "<セッション ID>" "<続きの指示>"
.\tools\ai.ps1 -Backend OpenCode -ReadOnly "<調査の指示>"
```

- 通常は書き込みとテスト実行が可能です。`-ReadOnly` は読み取り専用の調査やレビューに使います。
- Windows では Codex に `windows.sandbox="unelevated"` を渡します。サンドボックスの方式が未設定だと、Codex は `workspace-write` を指定しても読み取り専用で動き、シェルコマンドも拒否するためです。
- Codex の既定は、`-ReadOnly`（調査）が `gpt-6-luna` / `high`、通常実行（実装）が `gpt-6.2-sol` / `medium` です。実際の選択は [Codex モデル選択ガイド](docs/codex-model-routing.md) とタスクの計画に従い、CLI では `-Model` と `-Effort` で指定します。
- `-Backend OpenCode` は Codex の利用枠が切れたときなどの補欠です。OpenRouter の `openrouter/deepseek/deepseek-v4.1-flash-1017` / `high` に固定され、`-Model` と `-Effort` は指定できません。[OpenCode の設定](tools/ai-opencode.jsonc)
- 指示は位置引数または `-File` のどちらかで渡します。`-Timeout` は待機時間を秒で指定します（既定は 600 秒）。`-Session` には使用するバックエンドが発行したセッション ID を渡します。

上位モデルが計画を立て、親が直接担当するか委任するか、およびモデルと推論レベルを決めます。委任した調査の根拠と、実装の差分・検証結果を確認して受け入れます。[作業の委任とモデル選択](AGENTS.md#作業の委任とモデル選択)

### 委任履歴の記録

調査と実装の両方で、委任の呼び出しごとに `.local-notes/ai/runs/<試行ID>/` へ UTF-8 で記録します。試行ごとに1行の `attempt.jsonl`、指示の `request.md`、応答が得られた場合は `report.md` が揃います。成功した試行、途中で終わった試行、失敗した試行を集計できます。依頼・報告には秘密情報を含めないでください。

- CLI 経由の委任は `tools/ai.ps1` が開始と終了を記録します。`-Harness` には呼び出し元（`claude`、`gemini` など）を指定します。省略時は `cli` です。最後の `[ai]` 行にタスク ID と試行 ID が出ます。
- 最初の呼び出しのタスク ID は省略時に自動で発行されます。追加の指示、再試行、モデルの切り替えでは、同じ `-TaskId` を渡します。`-Session` はバックエンドの会話を再開する場合に使います。
- OpenCode の報告したドル額は `cost_usd` に記録します。取得できなければ `null` になります。終了前の分だけ計測できた場合は `cost_partial` が `true` になります。
- 上位モデルは実行結果を確認して、すべての試行に `accepted`、`needs_followup`、`rejected` のいずれかと短い所見を記録します。調査なら根拠の照合、実装なら差分と検証結果の確認が判断材料です。所見は成功時も「根拠を照合して採用」のように一言で十分です。

```powershell
.\tools\ai.ps1 -Harness claude -ReadOnly -Model gpt-6-luna -Effort high '<調査の指示>'
.\tools\ai-log.ps1 -Review -AttemptId '<試行ID>' -Verdict accepted -Note '根拠を照合して採用'
```

Codex の組み込みサブエージェントでは、上位モデルが毎回 `-Start` の返した試行 ID を控え、そのままの指示をサブエージェントに渡します。返答を受け取ったら `-Finish` にその本文を渡し、続けて同じ試行 ID で `-Review` します。呼び出しに失敗した場合も `-Finish` で `failed` または `timed_out` を記録します。異常終了で行が `running` のまま残った場合は、その試行の終了を確認してから `-Finish` で結果を補えます。

```powershell
$attempt = .\tools\ai-log.ps1 -Start -Harness codex -Backend CodexSubagent -Kind research -Model $model -Effort $effort -Request $request
# 上の指示を渡してサブエージェントを呼び、受け取った返答を $report に入れる。
.\tools\ai-log.ps1 -Finish -AttemptId $attempt -Execution completed -SessionId $agentId -Report $report
.\tools\ai-log.ps1 -Review -AttemptId $attempt -Verdict accepted -Note '根拠を照合して採用'
```

最初の組み込み呼び出しでタスク ID を省略した場合は、その試行 ID を後続の `-TaskId` に使います。実装の委任では `-Kind implementation` を指定します。

分析には `.\tools\ai-log.ps1 -List` を使います。全試行を JSON Lines として出力するので、たとえば次のようにハーネス・バックエンド・作業種別・モデル・エフォートごとに集計できます。受け入れまでにかかった実行時間や既知の費用は、タスク ID ごとに追加依頼と再試行を含めて合算できます。

```powershell
.\tools\ai-log.ps1 -List | ForEach-Object { ConvertFrom-Json -InputObject $_ } |
    Group-Object harness,backend,kind,model,effort,verdict | Select-Object Count,Name
```

## 動作する記述例

左右のセイバーを緑色の角柱にする、現行実装の作例の `blade` ブロックです。柄は含みません。[サンプルファイル](examples/blade-and-grip.scriptsaber)

```text
blade {
    let body = box(52mm, 32mm, 700mm).move(z = 350mm).color(#40C080).emission(1.5)
}
```

## ドキュメント

- [単一本体・単一窓口アーキテクチャ設計](docs/unified-runtime-architecture.md)
- [PC 版 Mod のビルド・インストール手順](docs/pc-mod.md)
- [Studio の編集・解析とセッション共有](docs/studio-architecture.md)
- [Web 版のビルド・使い方・実ブラウザー検証](hosts/web/README.md)
- [Windows 版のビルド・保存・ライブ操作](hosts/desktop/README.md)
- [PC 版 Mod で角柱の色と発光を指定する](docs/pc-mod.md#角柱の色と発光)
- [刃と柄に個別の形状・材質を指定する](docs/pc-mod.md#刃と柄を組み合わせる) · [2 部品の DSL サンプル](examples/blade-and-grip.scriptsaber)
- [Etched Saber の先細りの刃を作る](docs/pc-mod.md#輪郭を押し出して先細りの刃を作る) · [動作する刃の作例](examples/etched-blade.scriptsaber)
- [Etched Saber の部品を組み合わせる](docs/pc-mod.md#名前付きの部品を組み合わせる) · [動作する全体作例](examples/etched-saber.scriptsaber)
- [円錐を回転して刃先に置く](docs/pc-mod.md#円錐を回転して刃先に置く) · [動作する全体作例](examples/cone-and-rotate.scriptsaber)
- [作者や分類を JSON メタデータに記録する](docs/pc-mod.md#メタデータを添える)
- [Etched Saber のリブと刃本体の色を左右の速度で変える](docs/pc-mod.md#左右の速度でリブの色を更新する) · [動作する全体作例](examples/etched-saber.scriptsaber)
- [Etched Saber の模様と材質の照明を組み合わせる](docs/pc-mod.md#模様と材質の照明を組み合わせる) · [動作する全体作例](examples/etched-saber.scriptsaber)

## 今後の予定

GitHub Pages の公開先での動作確認は初回デプロイ後に行います。第三者向け API は PC Mod と Studio の仕様が定まってから整備します。[開発ロードマップ](docs/development-roadmap.md)

## ライセンス

[MIT License](LICENSE)
