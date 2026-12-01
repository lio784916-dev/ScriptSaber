# 申し送り

タスクをまたいで次の指示書セッションへ渡すこと。指示書セッションと受け入れセッションが更新する。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- なし

## 次のタスク候補

整理（推奨の順序：ハーネス → C# → ビルド出力。ハーネスは T004 の合格後に着手する）：

- **ハーネスの作例専用部分を汎用化する。** T004 の後の対象は、`-ExpectEtchedSaberFull` のスイッチと `EtchedSaberExpectation.cs`、`GripStripeProbe.cs`。汎用の期待値指定に寄せる。
- **C# を 1 か所にまとめる。** `src/` で Rust と混在している `src/BeatSaberMod`、`src/Interop`、`src/Unity`、`src/Shaders` をまとめる。`src/BeatSaberMod/.gitignore` はルートの `.gitignore` に一本化する。
- **ビルド出力を一本化する。** `target/`、`tools/Studio/target`、`tools/Studio/desktop/target` を `target/` にそろえる。`npm run build:wasm` と desktop の既定の出力先も対象。

機能：

- `on frame` でのトレイル色の更新。
- Studio Web と CLI でのトレイル描画。
- トレイルのグラデーション・複数色・`blend`・厚み。

## 現在の状態

- 統合ブランチ `experiment/opencode` で、指示書ベースの分業体制を試している。
- T001（経緯名のファイルと識別子の改名）：条件付き合格。`experiment/opencode` へマージした（`tasks/done/T001-rename-history-names/`）。
- T002（長い docs を削る）：第 2 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T002-trim-long-docs/`）。`doc-links`（`tools/CheckDocLinks.ps1`）を `full` の先頭に加えた。以降の整理で参照を書き換えるときは、これで確かめる。
- T003（COMMANDS.md に実行環境の前提を書く）：第 1 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T003-env-prerequisites/`）。`web-test`・`web-harness` はリポジトリのルートの PowerShell から `wsl.exe --cd ... bash -lc '...'` で実行する。環境を準備してよい範囲は COMMANDS.md の「実行環境の準備」に従う。`"` を含む引数のコマンドは Git Bash か `Select-String` で実行する。
- T004（作例を整理する）：第 1 回の受け入れで差し戻し（`tasks/active/T004-prune-examples/ACCEPT.md`）。受け入れ条件はすべて満たしたが、`-ExpectEtchedSaberFull` の材質期待値の照合が緩んだ点と、C# の `NamedMeshObservation` に残った `full` 引数を直す。次は実装セッション（`実装セッション。T004`）。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
