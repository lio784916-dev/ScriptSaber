# PLAN T004 作例を整理する

1 ステップ = 1 コミット。進捗は PROGRESS.md に書き、このファイルには書かない。

### S1 全体作例を `examples/` 直下へ移す

- 依存：なし
- 作業：
  - `git mv examples/design/etched-saber.scriptsaber examples/etched-saber.scriptsaber` を実行する。2 行目のコメントの相対パスを直す（SPEC 設計 1）。
  - `examples.rs` の `example!("etched-saber", "design/etched-saber")` を、新しいパスに合わせる。マクロの第 2 引数をなくすのは S2 で行ってよい。
  - 全体作例のパスを書き換える。対象は、Rust・Studio・Web のテストと WebHarness のシナリオ、文書、`tasks/example/T000-studio-check-trails/SPEC.md` である。
    - `docs/test-harness.md` の `examples\design\etched-saber.scriptsaber` も含む。
- 完了条件：
  - `doc-links`、`core-test`、`studio-test`、`desktop-test`、`web-test`
  - Git Bash で `git grep -n -E 'design[/\\]etched-saber' -- . ':!tasks/done' ':!tasks/active/T004-prune-examples'` の終了コードが 1

### S2 `green-prism` を削除する

- 依存：S1
- 作業：
  - `examples/green-prism.scriptsaber` を削除する。
  - 内蔵作例から `green-prism` を外す。`example!` の引数を 1 つにしてよい（SPEC 設計 2）。
  - `green-prism` を読むテスト・シナリオを、SPEC 設計 3 の目安で移す。
    - Rust：`tests/box_saber.rs`、`tools/Studio/engine/src/session.rs`、`tools/Studio/tests/cli.rs`、`tools/Studio/tests/cli/engine_actions.rs`、`tools/Studio/wasm/src/tests.rs`、`tools/Studio/desktop/src/session/tests.rs`、`tools/Studio/desktop/tests/window.rs`
    - Web：`tools/Studio/web/tests/host.test.mjs`、`sharing.test.mjs`
    - WebHarness：`baseline.mjs`、`bloom-scenarios.mjs`、`editor-scenarios.mjs`、`section-drag-scenarios.mjs`、`surface-scenarios.mjs`
    - 移し先の理由を DECISIONS に書く。
  - 内蔵作例の数と一覧の期待値を 6 件に合わせる。最終的な 4 件と並びは S4 で確定する。
  - 文書の `green-prism` を書き換える（SPEC 設計 5）。対象は、`README.md` の記述例、`docs/pc-mod.md` の「角柱の色と発光」、`docs/test-harness.md` の「刃の色と発光を比較する」、`docs/studio-cli.md`、`docs/studio-web.md`、`docs/studio-desktop.md` である。内蔵作例の数も 6 に合わせる。
- 完了条件：
  - `doc-links`、`core-test`、`studio-test`、`desktop-test`、`web-test`、`web-harness`
  - Git Bash で `git grep -n -i -E 'green.?prism' -- . ':!tasks/done' ':!tasks/active/T004-prune-examples'` の終了コードが 1
  - `tasks/HANDOFF.md` は指示書セッションで書き換え済みなので、一致しない。

### S3 TestHarness の Static・Motion スイッチを削除する

- 依存：S1
- 作業：
  - SPEC 設計 4 のとおり、次のファイルから `-ExpectEtchedSaberStatic`、`-ExpectEtchedSaberMotion` と、その単独の経路を削除する。
    - `tools/TestHarness/Run.ps1`、`RunCase.ps1`、`Watch.ps1`、`Common.ps1`
    - `tests/ScriptSaber.TestHarness/` の `HarnessRun.cs`、`EtchedSaberExpectation.cs`、`MotionCapture.cs`、`BladeObservation.cs`
  - `New-EtchedSaberStaticExpectation` を `New-EtchedSaberExpectation` に置き換える。
  - `docs/test-harness.md` の Static と Motion の節を削除し、検査の内容を `-ExpectEtchedSaberFull` の節へまとめる。
  - C# を変えるので、AGENTS.md の順で実機検証する。
    1. ゲームの終了を確認する。
    2. 再ビルドと再配置をする。
    3. 起動する。
  - SPEC「検証レベル」の D1・D2・D3 を、同じ常駐セッションで実行する。
- 完了条件：
  - `cs-build`、`doc-links`
  - D1・D2・D3 がすべて `ok: true`、`exitCode: 0`。D3 の結果 JSON に、SPEC 設計 4 の 12 個のゲートがすべて `true` で入っている。
  - Git Bash で `git grep -n -i -E 'ExpectEtchedSaber(Static|Motion)' -- . ':!tasks/done' ':!tasks/active/T004-prune-examples'` の終了コードが 1

### S4 `etched-saber-static` と `etched-saber-motion` を削除する

- 依存：S2、S3
- 作業：
  - `examples/etched-saber-static.scriptsaber` と `examples/etched-saber-motion.scriptsaber` を削除する。
  - 内蔵作例を、`compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の順の 4 件にする。次の一覧と数の期待値も 4 件に合わせる。
    - `engine_actions.rs`、`wasm/src/tests.rs`、`host.test.mjs`、`baseline.mjs`
  - 2 本を読むテストを、SPEC 設計 3 の目安で移す。対象は `src/native.rs`、`src/native/frame_api.rs`、`src/native/surface_api.rs`、`tests/frame.rs`、`tests/static_scene.rs` である。
    - 移し先の理由を DECISIONS に書く。
    - 削除してよいテストは、SPEC の許可事項にあるものだけである。
  - 文書を書き換える。
    - `README.md` のドキュメント一覧と内蔵作例の数
    - `docs/pc-mod.md` の「名前付きの部品を組み合わせる」と「左右の速度でリブの色を更新する」
    - `docs/studio-cli.md`、`docs/studio-web.md`、`docs/development-roadmap.md` の内蔵作例の数
- 完了条件：
  - `full`、`desktop-test`、`web-harness`
  - SPEC の A1・A2・A3 のコマンド
  - S3 で実機検証が済んでいる。S4 は C# と Rust DLL の製品側を変えないので、実機の再実行は不要。ただし、Rust コアの非テストコードを変えた場合は、D1〜D3 を再実行する。

## 差し戻し対応 第 1 回

ACCEPT 第 1 回の修正指示を、次のステップとして写す。

### R1-1 Etched の部品材質の照合を無条件に戻す

- 依存：なし
- 作業：
  - 修正指示 1。`tools/TestHarness/Common.ps1` の `Assert-EtchedSaberObservation` で、部品の材質期待値の照合から `$null -ne $part.expectedColor -and` を外し、`expectedColor` と `expectedEmission` を常に照合する。
- 完了条件：
  - Git Bash で `git grep -n -F 'null -ne $part.expectedColor' -- tools/TestHarness/Common.ps1` の終了コードが 1
  - `cs-build`

### R1-2 `NamedMeshObservation` の `Full` の名残を消す

- 依存：なし
- 作業：
  - 修正指示 2。`tests/ScriptSaber.TestHarness/EtchedSaberExpectation.cs` の `NamedMeshObservation` から `bool full` 引数と `full &&` の条件を削除し、表面と柄の縞の観測を常に行う。`BladeObservation.cs` の呼び出しから `true` を消す。
- 完了条件：
  - Git Bash で `git grep -n -E 'bool full|full &&|GameBladeTracksMovement, true' -- tests/ScriptSaber.TestHarness` の終了コードが 1
  - `cs-build`

### R1-3 実機で D1・D2・D3 を再検証する

- 依存：R1-1、R1-2
- 作業：
  - 修正指示 3。AGENTS.md の順（ゲームの終了確認、再ビルドと再配置、起動）で、SPEC「検証レベル」の D1・D2・D3 を同じ常駐セッションで実行し、`Stop.ps1` で止める。
- 完了条件：
  - D1・D2・D3 がすべて `ok: true`、`exitCode: 0`。D3 の結果 JSON に設計 4 の 12 ゲートがすべて `true`。
  - `doc-links`
  - 3 ケースの `runId` を REPORT に書く。
