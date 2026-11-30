# PLAN T000 Studio CLI の `check` にトレイル一覧を加える

> **記入例。** 実行しない。

1 ステップ = 1 コミット。進捗は PROGRESS.md に書き、このファイルには書かない。

### S1 `check` の応答に `trails` を加える

- 依存：なし
- 作業：
  - `tools/Studio/engine/src/session/authoring.rs` の `Session::check()` で、`definition.trails()` から `{"name", "kind"}` の配列を作り、`trails` キーで返す。
  - `tools/Studio/tests/cli.rs` の `check_lists_surviving_meshes_from_the_current_buffer_in_source_order` の期待 JSON に `trails` を加える。
- 完了条件：`cargo test --locked --manifest-path tools/Studio/Cargo.toml --target-dir target --test cli check_` が合格

### S2 トレイルの順序と削除のテストを加える

- 依存：S1
- 作業：
  - `tools/Studio/tests/cli.rs` に `check_lists_surviving_trails_in_source_order` を追加する。
  - 本文は `plane`、`line`、`plane` を束縛し、1 つ目を `delete` したもの。
  - 応答の `trails` が、残った 2 つのソース順と種類に一致することを確かめる。
- 完了条件：S1 と同じコマンドで、新規テストを含めて合格

### S3 文書を同期する

- 依存：S1
- 作業：`docs/studio-cli.md` の「`check`」の節で、成功時の JSON の例と説明に `trails` を加える。
- 完了条件：`studio-test`、`studio-lint` が合格。記述が S1 の出力と一致する
