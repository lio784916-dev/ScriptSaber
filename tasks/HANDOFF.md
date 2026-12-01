# 申し送り

タスクをまたいで次の指示書セッションへ渡すこと。指示書セッションと受け入れセッションが更新する。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- なし

## 次のタスク候補

機能：

- `on frame` でのトレイル色の更新。
- Studio Web と CLI でのトレイル描画。
- トレイルのグラデーション・複数色・`blend`・厚み。

## 現在の状態

- 統合ブランチ `experiment/opencode` で、指示書ベースの分業体制を試している。
- T001（経緯名のファイルと識別子の改名）：条件付き合格。`experiment/opencode` へマージした（`tasks/done/T001-rename-history-names/`）。
- T002（長い docs を削る）：第 2 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T002-trim-long-docs/`）。`doc-links`（`tools/CheckDocLinks.ps1`）を `full` の先頭に加えた。以降の整理で参照を書き換えるときは、これで確かめる。
- T003（COMMANDS.md に実行環境の前提を書く）：第 1 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T003-env-prerequisites/`）。`web-test`・`web-harness` はリポジトリのルートの PowerShell から `wsl.exe --cd ... bash -lc '...'` で実行する。環境を準備してよい範囲は COMMANDS.md の「実行環境の準備」に従う。`"` を含む引数のコマンドは Git Bash か `Select-String` で実行する。
- T004（作例を整理する）：第 2 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T004-prune-examples/`）。作例は `examples/` 直下の `compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の 4 本で、Studio の内蔵作例も同じ 4 件。TestHarness の Etched のスイッチは `-ExpectEtchedSaberFull` 1 本。
- T005（ハーネスの汎用化と C#・ビルド出力の配置整理）：指示書を確定し、実装待ち（`tasks/active/T005-generic-harness-and-layout/`）。HANDOFF にあった整理の候補 3 件をまとめて扱う。13 ステップで、自走できる長さの上限を試す。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
