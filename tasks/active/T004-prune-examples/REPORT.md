# REPORT T004

実装の各回の終わりに追記する。

<!-- 書式
## 第 1 回（<日付>、<最初のコミット>..<最後のコミット>）

### やったこと
- S1：
### ステップの結果
| ステップ | 結果 | コミット |
| --- | --- | --- |
### 最終確認
| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
### 変更ファイル
- `<path>`：<要約>
### 未完了・BLOCKED
- <B 番号と影響。なければ「なし」>
-->

## 第 1 回（2026-12-01、0e81819..b05903d）

### やったこと

- S1：`examples/design/etched-saber.scriptsaber` を `git mv` で `examples/etched-saber.scriptsaber` へ移し、2 行目のコメントの相対パスを直した。Rust・Studio・Web・WebHarness・文書の参照を新しいパスへ書き換えた。
- S2：`green-prism` を削除し、内蔵作例と、Rust・Studio・Web・WebHarness の検証を `blade-and-grip`、`compact-prism-core`、またはインライン入力へ移した。`example!` マクロを ID だけの引数にした。文書を 6 作例時点に合わせた。
- S3：TestHarness の `-ExpectEtchedSaberStatic`・`-ExpectEtchedSaberMotion` と単独経路を削除し、`New-EtchedSaberExpectation` と `expectEtchedSaberFull` 1 本にまとめた。C# の `EtchedSaberExpectation` から `Motion`・`Full` を消し、実機の D1〜D3 を通した。
- S4：`etched-saber-static`・`etched-saber-motion` を削除し、内蔵作例を `compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の 4 件にした。2 本を読む Rust テストを `etched-saber`、`compact-prism-core`、またはインライン入力へ移し、比較そのものが目的のテストだけを削除した。文書を 4 作例と全体作例の説明に直した。

### ステップの結果

| ステップ | 結果 | コミット |
| --- | --- | --- |
| S1 | 完了 | `0e81819` |
| S2 | 完了 | `50eb125` |
| S3 | 完了 | `adb1bea` |
| S4 | 完了 | `b05903d` |

### 最終確認

| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
| `doc-links` | 合格 | `all links resolve` |
| `core-test` | 合格 | `cargo test --offline --locked` |
| `core-lint` | 合格 | `cargo fmt --all -- --check` と `cargo clippy --offline --locked --all-targets -- -D warnings` |
| `studio-test` | 合格 | `cargo test --locked --manifest-path tools/Studio/Cargo.toml --target-dir target` |
| `studio-lint` | 合格 | `cargo fmt --all --manifest-path tools/Studio/Cargo.toml -- --check` と clippy |
| `web-test` | 合格 | `npm run typecheck && npm test && npm run build`（WSL） |
| `cs-build` | 合格 | `dotnet build ScriptSaber.sln -c Release ...` |
| `interop` | 合格 | `core-dll` の後に `InteropSmoke`。`PASS: Windows DLL returned named meshes, surface and per-frame materials, and position-aware diagnostics.` |
| `desktop-test` | 合格 | 3 件は WebView2 必須のため ignored（基点コミットと同じ） |
| `web-harness` | 合格 | 75 ゲートすべて合格。`target/web-harness/runs/6edd945e-0fa9-4202-8b34-dfdbd9911797/`。S2 時点の合格は `6e15cf18-f1bd-4cab-a907-f4ce3852b6fc` |
| `device` D1（既定入力） | 合格 | `runId 7f3c31fc6eb94e99927fafe5c1d34a5d`、`ok: true`、`exitCode: 0` |
| `device` D2（刃と柄） | 合格 | `runId 863ea26309294184823b80ff78ed202f`、`ok: true`、`exitCode: 0` |
| `device` D3（Etched Saber 全体） | 合格 | `runId 3207fbba50a5459a81e3ab5d806c2b58`、`ok: true`、`exitCode: 0`。12 ゲートすべて `true` |

- 実機は S3 の C# 変更後に同じ常駐セッション（`73d4d45ccfa54c80b0da3e90e25a696a`、PID 54740）で実行し、`Stop.ps1` で終了した。S4 は C# と Rust DLL の製品側を変えないため、PLAN のとおり再実行していない。
- A1：`git ls-files examples` は 4 ファイルのみ。
- A2：`git diff -M ac32158 HEAD -- examples` で `design/etched-saber` から 96% の rename。内容の差分は 2 行目のコメントだけ。ほかの 3 本は差分なし。
- A3：SPEC の `git grep` の終了コードは 1（一致なし）。

### 変更ファイル

- `README.md`：記述例・ドキュメント一覧・内蔵作例の数。
- `docs/development-roadmap.md`：内蔵作例の数。
- `docs/pc-mod.md`：作例のリンク、全体作例を使う説明。
- `docs/studio-cli.md`：内蔵作例の例と数。
- `docs/studio-desktop.md`：作例のパス。
- `docs/studio-vision.md`：作例のパス。
- `docs/studio-web.md`：内蔵作例の数、PNG 名、Bloom の説明。
- `docs/test-harness.md`：全体作例のパス、刃と柄の節、Etched の節。
- `docs/windows-interop.md`：作例のパス。
- `examples/etched-saber.scriptsaber`：`examples/design/` から移動（2 行目のコメントのみ変更）。
- `examples/green-prism.scriptsaber`、`examples/etched-saber-static.scriptsaber`、`examples/etched-saber-motion.scriptsaber`：削除。
- `src/native.rs`、`src/native/frame_api.rs`、`src/native/surface_api.rs`：テストの入力。
- `tests/box_saber.rs`、`tests/frame.rs`、`tests/static_scene.rs`、`tests/author_analysis.rs`、`tests/author_completion.rs`、`tests/geometry_scene.rs`、`tests/geometry_steps.rs`、`tests/partial_evaluation.rs`、`tests/surface.rs`：入力と期待値。
- `tools/Studio/engine/src/session/examples.rs`、`tools/Studio/engine/src/session.rs`、`tools/Studio/engine/tests/render_scene.rs`、`tools/Studio/src/render.rs`、`tools/Studio/tests/cli.rs`、`tools/Studio/tests/cli/engine_actions.rs`、`tools/Studio/wasm/src/tests.rs`：内蔵作例とテストの入力。
- `tools/Studio/desktop/src/session/tests.rs`、`tools/Studio/desktop/tests/window.rs`：作例名とパス。
- `tools/Studio/web/tests/host.test.mjs`、`tools/Studio/web/tests/sharing.test.mjs`：作例名と数。
- `tools/Studio/web/harness/baseline.mjs`、`bloom-scenarios.mjs`、`editor-scenarios.mjs`、`section-drag-scenarios.mjs`、`surface-scenarios.mjs`、`preview-controls-scenarios.mjs`、`sharing-scenarios.mjs`、`stepping-scenarios.mjs`：作例名・パス・ゲートの説明・PNG 名。
- `tools/TestHarness/Run.ps1`、`RunCase.ps1`、`Watch.ps1`、`Common.ps1`、`tests/ScriptSaber.TestHarness/BladeObservation.cs`、`EtchedSaberExpectation.cs`、`HarnessRun.cs`、`MotionCapture.cs`：Etched の期待値を 1 本化。
- `tasks/example/T000-studio-check-trails/SPEC.md`：作例のパス。
- `tasks/active/T004-prune-examples/`：PROGRESS、DECISIONS、REPORT。

### 未完了・BLOCKED

- なし。

## 第 2 回（2026-12-01、9a3c8e2..c6e87d6）

受け入れ第 1 回の差し戻しに対応した。修正指示を `PLAN.md` の「差し戻し対応 第 1 回」に R1-1〜R1-3 として写してから行った。

### やったこと

- R1-1：`tools/TestHarness/Common.ps1` の `Assert-EtchedSaberObservation` から `$null -ne $part.expectedColor -and` を外した。4 部品すべてで `expectedColor` と `expectedEmission` の照合を無条件に行う。基点の Full の経路と同じ判定に戻り、材質期待値が欠けた結果は失敗する。
- R1-2：`tests/ScriptSaber.TestHarness/EtchedSaberExpectation.cs` の `NamedMeshObservation` から `bool full` 引数と `full &&` の条件を削除し、`Surface` と `GripStripeProbe` を常に観測する。`BladeObservation.cs` の呼び出しから `true` を消した。結果 JSON の内容は変えていない（`expectEtchedSaberFull` のときだけ `NamedMeshObservation` を作るため、従来と同じ値）。
- R1-3：ゲームプロセスが 0 件であることを確認してから、`Start.ps1` で再ビルド・再配置・起動し、同じ常駐セッションで D1・D2・D3 を実行して `Stop.ps1` で止めた。あわせて SPEC の最終確認を 1 回実行した。

### ステップの結果

| ステップ | 結果 | コミット |
| --- | --- | --- |
| R1-1 | 完了 | `9a3c8e2` |
| R1-2 | 完了 | `c6e87d6` |
| R1-3 | 完了 | `（本コミット）` |

### 最終確認

| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
| `doc-links` | 合格 | `all links resolve` |
| `core-test` | 合格 | `cargo test --offline --locked` |
| `core-lint` | 合格 | `cargo fmt --all -- --check` と clippy `-D warnings` |
| `studio-test` | 合格 | `cargo test --locked --manifest-path tools/Studio/Cargo.toml --target-dir target` |
| `studio-lint` | 合格 | fmt `--check` と clippy `-D warnings` |
| `web-test` | 合格 | `npm run typecheck && npm test && npm run build`（WSL） |
| `cs-build` | 合格 | `dotnet build ScriptSaber.sln -c Release ...` |
| `interop` | 合格 | `core-dll` の後に `InteropSmoke`。`PASS: Windows DLL returned named meshes, surface and per-frame materials, and position-aware diagnostics.` |
| `desktop-test` | 合格 | 4 件合格。3 件は WebView2 必須のため ignored（基点コミットと同じ） |
| `web-harness` | 合格 | `runId 83c23bff-9559-419f-a328-d8ade40d75f0`、75 ゲート、`failedGates: []` |
| `device` D1（既定入力） | 合格 | `runId c7844aa3520b48f889095e4c1fd8fa92`、`ok: true`、`exitCode: 0` |
| `device` D2（刃と柄） | 合格 | `runId 36b5a32c03784132b600f913afc474aa`、`ok: true`、`exitCode: 0` |
| `device` D3（Etched Saber 全体） | 合格 | `runId 61a29632807f4fc89ad3ea43735d716b`、`ok: true`、`exitCode: 0`。12 ゲートすべて `true` |

- 実機は常駐セッション `f73495411b924c189ae77abbd3507a67`（PID 84344）で D1〜D3 を実行し、`Stop.ps1` で終了した（`gameExitCode: 0`、`forced: false`）。
- D3 の結果 JSON（`target/harness/runs/61a29632807f4fc89ad3ea43735d716b/result.json`）は `outcome: passed` で、設計 4 の 12 ゲートがすべて `true`。`observed.expectEtchedSaberFull` は `true` で、`expectEtchedSaberStatic`・`expectEtchedSaberMotion` のキーはない。左右 6 フレーム分の 24 個の部品観測すべてに `surface` が入っている。
- 差し戻しの確認方法：`git grep -n -F 'null -ne $part.expectedColor' -- tools/TestHarness/Common.ps1` と、`git grep -n -E 'bool full|full &&|GameBladeTracksMovement, true' -- tests/ScriptSaber.TestHarness` は、どちらも Git Bash で終了コード 1。

### 変更ファイル

- `tools/TestHarness/Common.ps1`：部品の材質期待値を無条件に照合する。
- `tests/ScriptSaber.TestHarness/EtchedSaberExpectation.cs`：`NamedMeshObservation` の `full` 引数と分岐を削除。
- `tests/ScriptSaber.TestHarness/BladeObservation.cs`：呼び出しから `true` を削除。
- `tasks/active/T004-prune-examples/`：PLAN、PROGRESS、REPORT。

### 未完了・BLOCKED

- なし。
