# 申し送り

タスクをまたいで次の指示書セッションへ渡すこと。指示書セッションと受け入れセッションが更新する。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- T006 の A10 の基点：SPEC の `7ede7e9` は指示書セッションのコミットより前で、範囲外の `.inbox/` と `tasks/HANDOFF.md` を拾う（BLOCKED B1）。`8afefab` に直す補正（`T006: Revise spec`）が要る。

## 次のタスク候補

整理：

- **T005 の受け入れの軽微な指摘。** `mod/ScriptSaber.TestHarness/MotionCapture.cs`・`StripeProbe.cs`・`SurfaceObservation.cs`、`tools/BuildSurfaceShader.ps1`、`tools/Studio/web/src/surface-shader.ts`、`tools/TestHarness/Run.ps1` に付いた UTF-8 の BOM を外す。`ScriptSaber.sln` 5 行目と `tools/BuildSurfaceShader.ps1` 10 行目の二重のバックスラッシュを単一にそろえる。あわせて、入力を開けないときの `handSpeedsDiffer` を `false` にするかを決める（今は `true`。SPEC T005 に明記なし）。

運用：

- **作業モデルへの委任 CLI の残り。** `.inbox/2026-12-01-ai-worker-cli.md` のうち T006（`ai verify`）以外を、次の順にタスクにする：`ai run`（読み取り専用）、`ai run --write` と運用文書の入れ替え（原本 7 節）、`ai task`。原本は全部の SPEC ができるまで受け箱に残す。

機能：

- `on frame` でのトレイル色の更新。
- Studio Web と CLI でのトレイル描画。
- トレイルのグラデーション・複数色・`blend`・厚み。

## 現在の状態

- 統合ブランチ `experiment/opencode` で、指示書ベースの分業体制を試している。
- T001（経緯名のファイルと識別子の改名）：条件付き合格。`experiment/opencode` へマージした（`tasks/done/T001-rename-history-names/`）。
- T002（長い docs を削る）：第 2 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T002-trim-long-docs/`）。`doc-links`（`tools/CheckDocLinks.ps1`）を `full` の先頭に加えた。以降の整理で参照を書き換えるときは、これで確かめる。
- T003（COMMANDS.md に実行環境の前提を書く）：第 1 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T003-env-prerequisites/`）。`web-test`・`web-harness` はリポジトリのルートの PowerShell から `wsl.exe --cd ... bash -lc '...'` で実行する。環境を準備してよい範囲は COMMANDS.md の「実行環境の準備」に従う。`"` を含む引数のコマンドは Git Bash か `Select-String` で実行する。
- T004（作例を整理する）：第 2 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T004-prune-examples/`）。作例は `examples/` 直下の `compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の 4 本で、Studio の内蔵作例も同じ 4 件。
- T005（ハーネスの汎用化と C#・ビルド出力の配置整理）：第 1 回の受け入れで条件付き合格。`experiment/opencode` へマージした（`tasks/done/T005-generic-harness-and-layout/`）。13 ステップを 1 回の実装で完了した。TestHarness の期待値は入力からコアで導き、CLI の期待値の引数は `-RequirePixels` だけ。ゲートは 22 個。C# は `mod/`（`ScriptSaber`、`ScriptSaber.TestHarness`、`InteropSmoke`）にあり、`src/`・`tests/` は Rust だけ。ビルド出力は C# が `target/dotnet`、Cargo がルートの `target/`、WASM が `target/wasm`。
- T006（検証コマンドを実行する `ai verify`）：第 1 回の受け入れで差し戻し。死んだ PID のロック、ID 全体のタイムアウト、差分の解析の 3 件を直す（`tasks/active/T006-ai-verify/`）。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
