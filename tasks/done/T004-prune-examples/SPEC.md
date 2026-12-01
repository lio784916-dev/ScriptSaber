# SPEC T004 作例を整理する

- タスクブランチ：`task/T004-prune-examples`
- 基点コミット：`ac32158`
- 元の文書：なし（`tasks/HANDOFF.md` の「次のタスク候補」の「作例を整理する」）

## 目的

`examples/` には 7 本の作例があり、次の 3 つの問題がある。

- 1 本だけが `examples/design/` に分かれている。
- 役割の重なる作例がある。
  - `etched-saber-static` と `etched-saber-motion` は、全体作例 `design/etched-saber` の部分集合である。
  - `green-prism` の刃は、`blade-and-grip` の刃と同じである。
- 重なった作例ごとに、テスト・WebHarness・TestHarness のスイッチ・文書が並んでいる。

作例を次の 4 本に絞り、`examples/` に平置きする。あわせて、消す作例に付いた検証と文書を一本化する。

- `compact-prism-core`
- `blade-and-grip`
- `etched-blade`
- `etched-saber`

## 設計

### 1. 作例の最終形

| ファイル | 役割 | 内容 |
| --- | --- | --- |
| `examples/compact-prism-core.scriptsaber` | プレイヤー色の角柱。TestHarness の既定入力、InteropSmoke の入力 | 変えない |
| `examples/blade-and-grip.scriptsaber` | 固定色・発光倍率の刃と柄。`line` トレイル | 変えない |
| `examples/etched-blade.scriptsaber` | 輪郭の押し出しと `endScale` | 変えない |
| `examples/etched-saber.scriptsaber` | Etched Saber の全体作例（名前付き部品、`delete`、`on frame`、模様、MatCap、`stock`） | `examples/design/etched-saber.scriptsaber` を `git mv` で移す。2 行目のコメントの相対パス `../etched-blade.scriptsaber` を、移動後の位置で正しいパスに直す。ほかは変えない |

- 次の 3 本を削除する。
  - `examples/green-prism.scriptsaber`
  - `examples/etched-saber-static.scriptsaber`
  - `examples/etched-saber-motion.scriptsaber`
- `examples/design/` をなくす。
- 作例の DSL 本文は変えない（移動に伴うコメントの修正だけ）。

### 2. Studio の内蔵作例

`tools/Studio/engine/src/session/examples.rs` の `builtin_examples()` を、次の 4 件にする。並びは単純なものから複雑なものへ、ID とファイル名を一致させる。

1. `compact-prism-core`
2. `blade-and-grip`
3. `etched-blade`
4. `etched-saber`

- `example!` マクロの第 2 引数（`design/` 付きのパス）が要らなくなる。ID とファイル名が一致するので、引数 1 つにしてよい。マクロの形は実装に委ねる。
- Studio Web の初期選択（`tools/Studio/web/src/main.ts` の `initialExample = "etched-saber"`）は変えない。
- 文書とテストにある内蔵作例の数（「七つ」「seven」「7」）は、4 に合わせる。

### 3. 削除する作例に付いた検証の移し先

削除する作例を読んでいたテスト・シナリオは、検証していた不変条件を保ったまま、次のどれかへ移す。どれに移すかは、各テストの意図に合わせて実装に委ねる。

- 残る 4 本の作例
- テスト内に書いたインライン入力

目安は次のとおり。

| 元の作例 | 元の用途 | 移し先の目安 |
| --- | --- | --- |
| `green-prism` | 固定色・発光倍率 1.5 の刃 | `blade-and-grip`（刃が同じ）。柄が邪魔になる計測では、シナリオ内に旧 `green-prism` 相当のインライン入力を書いてよい |
| `green-prism` | 内蔵作例の切り替え・開き直しの相手 | `blade-and-grip` か `compact-prism-core` |
| `etched-saber-static` | 名前付き 4 部品の順序・境界・材質 | `etched-saber`。材質の期待値は全体作例の値に変える |
| `etched-saber-static` | `on frame` が空で、フレームプログラムを持たない定義 | `compact-prism-core`、`etched-blade`、またはインライン入力 |
| `etched-saber-motion` | 更新 1 件のフレームプログラム、表面設定を持たない定義 | `etched-saber`（更新 2 件）、`etched-blade`、またはインライン入力 |

削除してよいテストは、削除する作例どうしや、削除する作例と全体作例を比べること自体が目的のものに限る。

- `tests/frame.rs` の `motion_sample_keeps_the_static_geometry_and_materials`
- `src/native/surface_api.rs` の `opens_the_full_design_with_surface_snapshots_and_motion` のうち、全体作例と `MOTION` の形状を比べる部分。テスト関数そのものは残す

WebHarness のゲートの ID は変えない。ゲートの説明文（`Green Prism` などの作例名）と、撮影する PNG の名前（`bloom-green-prism.png`、`surface-green-lit` など）は、移し先の作例に合わせて直す。

### 4. TestHarness の Etched スイッチ

`-ExpectEtchedSaberFull` は、`-ExpectEtchedSaberStatic` と `-ExpectEtchedSaberMotion` の検査をすべて含む。そこで、Static と Motion のスイッチと、その単独の経路を削除する。

- `tools/TestHarness/Run.ps1`、`RunCase.ps1`、`Watch.ps1`
  - `-ExpectEtchedSaberStatic` と `-ExpectEtchedSaberMotion` を削除する。
  - `-ExpectEtchedSaberFull` だけを残す。スイッチ名は変えない。
- `tools/TestHarness/Common.ps1`
  - `New-EtchedSaberStaticExpectation` を、引数のない `New-EtchedSaberExpectation` に置き換える。全体作例の期待値だけを返す。
  - 期待値オブジェクトの `expectEtchedSaberStatic`、`expectEtchedSaberMotion` は削除する。Etched の判定は `expectEtchedSaberFull` 1 つで行う。
  - これに合わせて、`Get-ExpectedReplacementRendererCount`、`Assert-...` 系の分岐、`Assert-CaseResult` のゲート一覧を直す。
- `tests/ScriptSaber.TestHarness/`（`HarnessRun.cs`、`EtchedSaberExpectation.cs`、`MotionCapture.cs`、`BladeObservation.cs` ほか）
  - 要求 JSON と結果 JSON の `expectEtchedSaberStatic`、`expectEtchedSaberMotion` を削除する。`expectEtchedSaberFull` を残す。
  - `EtchedSaberExpectation` の `Motion`・`Full` の区別を削除する。Etched の期待値があれば、常に全体作例として判定する。
  - この JSON は、PowerShell と C# のあいだの内部形式である。互換分岐は作らない。
- 判定の中身は変えない。Full のケースで検査するゲートの集合は、基点コミットと同じにする。基点コミットの `Assert-CaseResult` で、Full のときに加わるゲートは次の 12 個である。
  - `bladeProfile`
  - `allFramesNamedMeshPresence`、`allFramesNamedMeshGeometry`、`allFramesNamedMeshPlacement`、`allFramesNamedMeshMaterial`
  - `allFramesMotionRibPixels`、`motionRibVariesWithSpeed`、`motionRibDiffersBetweenHands`
  - `motionBodyVariesWithSpeed`、`motionBodyDiffersBetweenHands`、`allFramesEtchedSurfaceUniforms`、`allFramesGripStripeContrast`
- `GripStripeProbe.cs` と、Full の判定の汎用化は、このタスクでは行わない（次のタスク候補）。

### 5. 文書

参照を書き換えるだけでなく、消した作例を前提にした説明を直す。文言は実装に委ねる。

- `README.md`
  - 「動作する記述例」：`blade-and-grip` の `blade` ブロック（現在の掲載コードと同じ）を示し、リンク先を `examples/blade-and-grip.scriptsaber` にする。
  - ドキュメントの一覧：Etched の項目のリンク先を、残る作例（`etched-blade` か `etched-saber`）にする。項目をまとめてもよい。
  - 冒頭の内蔵作例の数を直す。
- `docs/pc-mod.md`
  - 「角柱の色と発光」のサンプルのリンク先を `blade-and-grip` にする。
  - 「名前付きの部品を組み合わせる」と「左右の速度でリブの色を更新する」は、全体作例 `etched-saber` を参照する説明に直す。全体作例は `rib` に加えて `body` も更新するので、その事実と食い違わないようにする。
  - 全体作例へのリンクのパスを直す。
- `docs/test-harness.md`
  - 「Etched Saber の静的な 4 部品を検証する」と「左右の速度で変わるリブの色を検証する」の節を削除する。検査の内容は「Etched Saber の表面表現を検証する」の節（`-ExpectEtchedSaberFull`）へまとめる。節の名前は実装に委ねる。
  - 「刃の色と発光を比較する」の `green-prism` の例を、`blade-and-grip` に置き換える。柄の期待値の引数も付ける。次の節「刃と柄を同時に検証する」と重なるなら、1 つの節にまとめてよい。
- `docs/studio-cli.md`、`docs/studio-web.md`、`docs/studio-desktop.md`、`docs/studio-vision.md`、`docs/windows-interop.md`、`docs/development-roadmap.md`
  - 作例名・パス・内蔵作例の数を直す。
- `tasks/example/T000-studio-check-trails/SPEC.md`（記入例）
  - `examples/design/etched-saber.scriptsaber` のパスを `examples/etched-saber.scriptsaber` に直す。

## インターフェース

- Studio の内蔵作例（CLI・Desktop・WASM の `examples`／`example NAME`、Web の **Built-in example**）
  - `green-prism`、`etched-saber-static`、`etched-saber-motion` を削除する。
  - 並びを `compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` にする。
- TestHarness CLI（`Run.ps1`、`RunCase.ps1`、`Watch.ps1`）
  - `-ExpectEtchedSaberStatic` と `-ExpectEtchedSaberMotion` を削除する。
- TestHarness の要求 JSON と結果 JSON
  - `expectEtchedSaberStatic` と `expectEtchedSaberMotion` を削除する。
- 次は変えない。
  - DSL
  - Rust コアの公開 API
  - ネイティブ DLL の ABI
  - 製品 Mod

## 関連ファイル

| パス | 読む理由・変える内容 |
| --- | --- |
| `examples/` | 作例の移動・削除（設計 1） |
| `tools/Studio/engine/src/session/examples.rs` | 内蔵作例の一覧（設計 2） |
| `tools/Studio/engine/src/session.rs` | テストが `green-prism` と `design/etched-saber` を読む（834 行・758 行付近） |
| `tools/Studio/engine/tests/render_scene.rs` | 全体作例のパス |
| `tools/Studio/src/render.rs` | テストの全体作例のパス |
| `tools/Studio/tests/cli.rs` | 全体作例のパスと `green-prism` の読み込み |
| `tools/Studio/tests/cli/engine_actions.rs` | 内蔵作例の一覧と、作例ごとの期待値（`green-prism` の分岐を消す） |
| `tools/Studio/wasm/src/tests.rs` | 内蔵作例の数（7）と、`green-prism` の開き直し |
| `tools/Studio/desktop/src/session/tests.rs` | `example green-prism` |
| `tools/Studio/desktop/tests/window.rs` | `example green-prism` と全体作例のパス |
| `tools/Studio/web/tests/host.test.mjs` | 内蔵作例の数（7）と `green-prism` |
| `tools/Studio/web/tests/sharing.test.mjs` | `example green-prism` |
| `tools/Studio/web/harness/baseline.mjs` | 内蔵作例の ID の一覧と、ゲート `built-in-examples` の説明 |
| `tools/Studio/web/harness/bloom-scenarios.mjs` | `bloom-fixed-color` の対象（`green-prism`）と PNG 名 |
| `tools/Studio/web/harness/editor-scenarios.mjs` | `example-switch` の相手（`greenId`）と、作例ファイルの読み込み |
| `tools/Studio/web/harness/section-drag-scenarios.mjs` | `green-prism` を開いて戻す前後処理と、全体作例のパス |
| `tools/Studio/web/harness/surface-scenarios.mjs` | `basic-lighting-emission` の対象（`green-prism` の `.emission(1.5)` を書き換える）と、全体作例のパス |
| `tools/Studio/web/harness/preview-controls-scenarios.mjs`、`sharing-scenarios.mjs`、`stepping-scenarios.mjs` | 全体作例のパス |
| `tools/Studio/web/src/main.ts` | 読むだけ。初期選択は `etched-saber` のまま |
| `src/native.rs` | テストが `etched-saber-static` を読む（`indexed_abi_exposes_order_names_materials_and_meshes`） |
| `src/native/frame_api.rs` | テストが `etched-saber-motion`（`ETCHED`）と `etched-saber-static`（`STILL`）を読む |
| `src/native/surface_api.rs` | テストが全体作例（`FULL`）と `etched-saber-motion`（`MOTION`）を読む |
| `tests/frame.rs` | `STATIC`・`MOTION`・`FULL` を使うテスト |
| `tests/static_scene.rs` | `etched-saber-static` の名前付き 4 部品の検証 |
| `tests/box_saber.rs` | `green-prism`（`GREEN`）を使うテスト |
| `tests/author_analysis.rs`、`author_completion.rs`、`geometry_scene.rs`、`geometry_steps.rs`、`partial_evaluation.rs`、`surface.rs` | 全体作例のパス |
| `tools/TestHarness/Run.ps1`、`RunCase.ps1`、`Watch.ps1` | Etched のスイッチ（設計 4） |
| `tools/TestHarness/Common.ps1` | `New-EtchedSaberStaticExpectation`、`Get-ExpectedReplacementRendererCount`、`Assert-CaseResult` ほか、`expectEtchedSaber*` の分岐（設計 4） |
| `tests/ScriptSaber.TestHarness/HarnessRun.cs` | 要求 JSON と結果 JSON の `expectEtchedSaber*` |
| `tests/ScriptSaber.TestHarness/EtchedSaberExpectation.cs` | `Motion`・`Full` の区別を消す |
| `tests/ScriptSaber.TestHarness/MotionCapture.cs` | `AddNamedMeshAssertions` の `expected.Motion`・`expected.Full` の分岐 |
| `tests/ScriptSaber.TestHarness/BladeObservation.cs` | `expectedEtched.Full` の参照 |
| `README.md` | 記述例・ドキュメント一覧・内蔵作例の数（設計 5） |
| `docs/pc-mod.md` | 作例へのリンクと、Etched の説明（設計 5） |
| `docs/test-harness.md` | Etched の 3 つの節と、`green-prism` の例（設計 5） |
| `docs/studio-cli.md`、`studio-web.md`、`studio-desktop.md`、`studio-vision.md`、`windows-interop.md`、`development-roadmap.md` | 作例名・パス・数 |
| `tasks/example/T000-studio-check-trails/SPEC.md` | 全体作例のパス |
| `tasks/COMMANDS.md` | 検証コマンドと、実機の手順 |

## 変更範囲

- 変更してよい：
  - 上の「関連ファイル」にあるファイル
  - `examples/` のファイルの移動・削除
  - 削除する作例の名前やパスを含む、ほかの追跡ファイル（`git grep` で見つかったもの）の該当箇所
- 新規作成してよい：なし（`git mv` による `examples/etched-saber.scriptsaber` の移動を除く）

## 削除・一本化の対象

- `examples/green-prism.scriptsaber`、`examples/etched-saber-static.scriptsaber`、`examples/etched-saber-motion.scriptsaber`
- `examples/design/`（移動後に空になるディレクトリ）
- 内蔵作例 `green-prism`、`etched-saber-static`、`etched-saber-motion`
- `example!` マクロの第 2 引数（ID とファイル名が一致するため）
- TestHarness の `-ExpectEtchedSaberStatic`、`-ExpectEtchedSaberMotion` と、その単独の経路
  - `New-EtchedSaberStaticExpectation` の `-Motion`・`-Full` 引数
  - 期待値オブジェクト・要求 JSON・結果 JSON の `expectEtchedSaberStatic`、`expectEtchedSaberMotion`
  - `EtchedSaberExpectation` の `Motion`・`Full`
- `tests/frame.rs` の `motion_sample_keeps_the_static_geometry_and_materials`
- `docs/test-harness.md` の Static と Motion の節

## 触らないもの

- 残す 4 本の作例の DSL 本文
- DSL、Rust コアの公開 API、ネイティブ DLL の ABI、製品 Mod（`src/BeatSaberMod/`）
- TestHarness の `-ExpectEtchedSaberFull` の判定内容、`GripStripeProbe.cs`、そのほかの期待値の引数
- TestHarness の既定入力（`compact-prism-core`）
- Studio Web の初期選択（`etched-saber`）と UI
- WebHarness のゲート ID
- `tasks/done/`（過去の記録）

## 許可事項（書かれていないものは禁止）

- 公開インターフェースの変更：「インターフェース」の節に書いたものに限る。
- 依存の追加：なし
- データの削除：「削除・一本化の対象」に書いたファイルとディレクトリに限る。
- テストの変更（削除・期待値の変更）：
  - 削除する作例を読むテスト・シナリオの入力を、設計 3 に従って移す。
    - 対象：Rust、Studio、Web の単体テスト、WebHarness のシナリオ
    - 入力の変更に伴う期待値の変更を許す。期待値の例は、静的材質の色・発光倍率、ステップ数、更新件数、メッシュ名の一覧である。
  - 内蔵作例の数と一覧の期待値を、4 件の新しい一覧に変える。
  - `tests/frame.rs` の `motion_sample_keeps_the_static_geometry_and_materials` を削除する。
  - `src/native/surface_api.rs` の `opens_the_full_design_with_surface_snapshots_and_motion` から、全体作例と `MOTION` の形状を比べる部分を削除する。
  - WebHarness のゲートの説明文と PNG の名前を、移し先の作例に合わせて変える。
  - TestHarness の Static・Motion の経路の削除に伴い、PowerShell と C# の判定コードを、設計 4 のとおりに変える。
  - 上記のどれでも、検証していた不変条件そのものを弱めてはならない。弱めずに移せないときは、BLOCKED に記録する。

## 制約

- 作例の移動は `git mv` で行い、履歴を追えるようにする。
- 実機の検証は、AGENTS.md の「PC 版の実機検証」と COMMANDS.md の `device` に従う。

## 受け入れ条件

| # | 条件 | 検証方法 |
| --- | --- | --- |
| A1 | `examples/` の追跡ファイルが、`blade-and-grip.scriptsaber`、`compact-prism-core.scriptsaber`、`etched-blade.scriptsaber`、`etched-saber.scriptsaber` の 4 つだけで、サブディレクトリがない | `git ls-files examples` |
| A2 | `examples/etched-saber.scriptsaber` が、基点コミットの `examples/design/etched-saber.scriptsaber` と、2 行目のコメントの相対パスを除いて一致する。ほかの 3 本は基点コミットから変わっていない | `git diff -M <基点コミット> HEAD -- examples` |
| A3 | 削除した作例の名前・旧パス・削除したスイッチへの参照が、過去の記録と本タスクのフォルダーの外に残っていない | 表の下の A3 のコマンド（Git Bash）の終了コードが 1（一致なし） |
| A4 | Studio の内蔵作例が、`compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の順の 4 件である | `studio-test`（`built_in_examples_work_without_files_and_switching_detaches_the_previous_source`）、`web-test`（`host.test.mjs`）、`web-harness`（ゲート `built-in-examples`） |
| A5 | 文書のリンクが切れていない | `doc-links` |
| A6 | Rust・Studio・Web・C# の全体確認が通る | `full`、`desktop-test` |
| A7 | WebHarness のすべてのゲートが合格する。ゲート ID の集合は基点コミットと同じである | `web-harness` |
| A8 | TestHarness の `-ExpectEtchedSaberFull` のケースが合格し、結果 JSON に設計 4 の 12 個のゲートがすべて `true` で入っている | 実機ケース D3 |
| A9 | Etched 以外の経路（既定入力、刃と柄）が、スイッチ削除後も合格する | 実機ケース D1、D2 |
| A10 | `Run.ps1`、`RunCase.ps1`、`Watch.ps1` に `-ExpectEtchedSaberStatic` と `-ExpectEtchedSaberMotion` がない | A3 の `git grep` |

A3 のコマンド（Git Bash で実行する。パターンに `|` と `\` を含むため）：

```bash
git grep -n -i -E 'green.?prism|etched-saber-(static|motion)|design[/\\]etched-saber|ExpectEtchedSaber(Static|Motion)' -- . ':!tasks/done' ':!tasks/active/T004-prune-examples'
```

## 検証レベル

- 最終確認：`full` ＋ `desktop-test` ＋ `web-harness` ＋ `device`
- 実機（`device`）：同じ常駐セッションで、次の 3 ケースを実行する。どれも `ok` が `true` で、`exitCode` が 0。

```powershell
$session = & .\tools\TestHarness\Start.ps1 -BeatSaberDir .\target\harness\instance | ConvertFrom-Json
# D1：既定入力（compact-prism-core、プレイヤー色）
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId -RequireBladePixels
# D2：刃と柄（固定色・発光倍率）
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId `
    -InputPath .\examples\blade-and-grip.scriptsaber `
    -ExpectedColor '#40C080' -ExpectedEmission 1.5 -RequireBladePixels `
    -ExpectedHandleBoundsMm @(65, 50, 150) `
    -ExpectedHandleColor '#C06030' -ExpectedHandleEmission 0.5 -RequireHandlePixels
# D3：Etched Saber の全体作例
& .\tools\TestHarness\RunCase.ps1 -SessionId $session.sessionId `
    -InputPath .\examples\etched-saber.scriptsaber -ExpectEtchedSaberFull
& .\tools\TestHarness\Stop.ps1 -SessionId $session.sessionId
```

- D3 の結果 JSON の `assertions` に、設計 4 の 12 個のゲートがすべて `true` で入っていることを確認する。
- 3 ケースの `runId` と結果 JSON の場所を REPORT に書く。

## 実装ルール（このタスク固有）

- 参照の書き換えでは、パスだけでなく、消した作例を前提にした説明文・ゲートの説明・テスト名・定数名も直す。たとえば `const GREEN`、`greenId`、`MOTION` である。
- テストの移し先を選んだ理由は、作例ごとに DECISIONS に 1 行ずつ書く。
