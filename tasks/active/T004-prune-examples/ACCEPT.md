# ACCEPT <ID>

受け入れセッションが回ごとに追記する。

<!-- 書式
## 第 1 回（<日付>）

- 判定：合格 / 条件付き合格 / 差し戻し
- 対象：<基点コミット>..<HEAD のコミット>

### 受け入れ条件
| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | | |

### 範囲・禁止事項・整理・記録
- 範囲：
- 禁止事項：
- 整理：
- 記録：

### 指摘
- <条件付き合格の軽微な指摘。なければ「なし」>

### 修正指示（差し戻しのとき）
1. 対象：／期待する状態：／確認方法：
-->

## 第 1 回（2026-12-01）

- 判定：差し戻し
- 対象：`ac32158..41d0e2b`

### 受け入れ条件

| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | 合格 | `git ls-files examples` は `blade-and-grip`、`compact-prism-core`、`etched-blade`、`etched-saber` の 4 ファイルのみ。`examples/design/` の追跡ファイルは 0 件 |
| A2 | 合格 | `git diff -M ac32158 HEAD -- examples`：`design/etched-saber` から 96% の rename で、差分は 2 行目のコメント（`../etched-blade.scriptsaber` → `etched-blade.scriptsaber`）だけ。残る 3 本は差分なし |
| A3 | 合格 | SPEC の A3 の `git grep`（Git Bash）の終了コードが 1 |
| A4 | 合格 | `studio-test` の `built_in_examples_work_without_files_and_switching_detaches_the_previous_source` が ok（4 件の順の一覧を照合）。`web-test` の `host.test.mjs` が合格。`web-harness` のゲート `built-in-examples` が合格 |
| A5 | 合格 | `doc-links` の終了コード 0 |
| A6 | 合格 | `doc-links`、`core-test`、`core-lint`、`studio-test`、`studio-lint`、`web-test`、`cs-build`、`core-dll`→`interop`（`PASS: Windows DLL returned ...`）、`desktop-test` がすべて終了コード 0。`desktop-test` の ignored 3 件は WebView2 必須のもので、基点と同じ |
| A7 | 合格 | `web-harness`：`runId 670e6b2b-aa7c-4599-af4b-02c1313d9021`、`passed: true`、75 ゲート、`failedGates: []`。シナリオのソースから抜き出したゲート ID の集合（72 件）が基点と一致 |
| A8 | 合格 | D3：`runId 1b4c4e0a2068434380acb117d038902b`、`ok: true`、`exitCode: 0`。設計 4 の 12 ゲートがすべて `true`。`observed.expectEtchedSaberFull` が `true` で、`expectEtchedSaberStatic`・`expectEtchedSaberMotion` のキーはない |
| A9 | 合格 | D1：`runId 8c2a8681cd76496f8e1803c6608ab956`、D2：`runId 2623ae048d0e4a6387c09097d1e499b4`。どちらも `ok: true`、`exitCode: 0`。常駐セッション `c7f9a7bcf55e4f93bb2d759826d0ca1f` は `Stop.ps1` で終了（`gameExitCode: 0`、`forced: false`） |
| A10 | 合格 | A3 の `git grep` で一致なし |

- 実機の結果 JSON は `target/harness/runs/<runId>/result.json`。チェックのログは `target/accept-T004/`。

### 範囲・禁止事項・整理・記録

- 範囲：変更ファイルはすべて SPEC の「関連ファイル」か、旧作例名・旧パスを含む追跡ファイルに収まる。新規ファイルはない（`git mv` を除く）。
- 禁止事項：
  - 依存の追加なし（`Cargo.toml`、`Cargo.lock`、`package.json`、`package-lock.json`、`*.csproj` の差分なし）。
  - テストの削除は、SPEC の許可事項の 2 つ（`motion_sample_keeps_the_static_geometry_and_materials`、`surface_api.rs` の形状比較）と、`surface_api.rs` の `MOTION` の `PartMissing` 確認。最後のものは同じテスト内のインライン入力が index 1・3 の `PartMissing` を確かめており、D4 の理由で妥当と判断した。
  - **違反 1 件**：`tools/TestHarness/Common.ps1` の `Assert-EtchedSaberObservation` で、部品の材質期待値の照合が `if ($null -ne $part.expectedColor -and (...))` になった。基点の Full の経路では `$Motion` が真なので照合が常に行われ、`expectedColor` が欠けた結果は失敗した。今は欠けた結果がこの照合を素通りし、`expectedEmission`（`1, 1.5, 1, 1`）の照合も行われない。SPEC 設計 4「判定の中身は変えない」と「触らないもの」の `-ExpectEtchedSaberFull` の判定内容に反する。今回の D3 では 48 件の記録すべてに `expectedColor` があり、実害は出ていない。
- 整理：
  - 削除・一本化の対象は消えている。`examples/design/` は Git に追跡されていない（作業ツリーには空のディレクトリが残るが、Git の管理外）。
  - **残存 1 件**：`tests/ScriptSaber.TestHarness/EtchedSaberExpectation.cs` の `NamedMeshObservation` のコンストラクターに `bool full` 引数と `full &&` の分岐が残り、唯一の呼び出し元 `BladeObservation.cs` は常に `true` を渡す。設計 4 で消す `Full` の区別の名残で、使われない分岐である。
  - デバッグ出力・`TODO`・コメントアウトは見当たらない。文書は 4 作例と `-ExpectEtchedSaberFull` 1 本の説明に同期している。
- 記録：DECISIONS の D1〜D5 は SPEC の範囲内。BLOCKED は空。PROGRESS と REPORT はコミット（`0e81819`、`50eb125`、`adb1bea`、`b05903d`）と一致する。

### 指摘

- なし（下の修正指示を参照）

### 修正指示（差し戻しのとき）

1. 対象：`tools/TestHarness/Common.ps1` の `Assert-EtchedSaberObservation`（部品の材質期待値の照合）／期待する状態：基点の Full の経路と同じく、4 部品すべてで照合を無条件に行う。`expectedColor` が欠けているか `$colors[$index]` と異なるとき、または `expectedEmission` が有限数でないか `$emissions[$index]` と異なるときに throw する。`$null -ne $part.expectedColor -and` の条件を残さない／確認方法：Git Bash で `git grep -n -F 'null -ne $part.expectedColor' -- tools/TestHarness/Common.ps1` の終了コードが 1。`cs-build`。実機 D3 が `ok: true`、`exitCode: 0` で、12 ゲートがすべて `true`。
2. 対象：`tests/ScriptSaber.TestHarness/EtchedSaberExpectation.cs` の `NamedMeshObservation` と、`BladeObservation.cs` の呼び出し／期待する状態：`bool full` 引数と `full &&` の条件を削除し、表面の観測（`Surface`）と柄の縞の観測を常に行う。呼び出し元は `true` を渡さない。結果 JSON の内容は変えない／確認方法：Git Bash で `git grep -n -E 'bool full|full &&|GameBladeTracksMovement, true' -- tests/ScriptSaber.TestHarness` の終了コードが 1。`cs-build`。実機 D3 で `allFramesEtchedSurfaceUniforms` と `allFramesGripStripeContrast` が `true`。
3. 対象：実機の再検証（C# を変えるため）／期待する状態：AGENTS.md の順（ゲームの終了確認、再ビルドと再配置、起動）で、SPEC「検証レベル」の D1・D2・D3 を同じ常駐セッションで実行し、すべて `ok: true`、`exitCode: 0`。D3 は 12 ゲートがすべて `true`。`runId` を REPORT に書く／確認方法：`device`（D1・D2・D3）、`cs-build`、`doc-links`。
