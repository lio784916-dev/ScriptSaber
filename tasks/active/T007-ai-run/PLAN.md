# PLAN T007 作業モデルに読み取り専用の仕事を渡す `ai run`

1 ステップ = 1 コミット。進捗は PROGRESS.md に書き、このファイルには書かない。

### S1 プロセスの実行部の共有

- 依存：なし
- 作業：
  - `ai verify` のプロセスの起動・期限・ツリーの停止を、`ai run` からも使える形に切り出す。
  - `ai verify` の挙動は変えない。
- 完了条件：`ai verify ai-test ai-lint`

### S2 `ai run` の起動と出力

- 依存：S1
- 作業：
  - `config.toml`、`opencode.jsonc`、`prompts/run.md` を作る（設計 2・3・4）。
  - 引数の解釈、メッセージの組み立て、opencode の起動、JSONL の取り出しを実装する（設計 1・3・5）。
  - 成果物、標準出力、終了コードを実装する（設計 6）。
  - A2・A4・A5・A6 のテストを書く。偽の opencode を使う。
  - `docs/ai-cli.md` を書く。`README.md` の補助ツールの表を直す。
- 完了条件：`ai verify ai-test ai-lint doc-links`

### S3 返答の検査

- 依存：S2
- 作業：
  - `sections`・`citations`・`readonly` の検査を実装する（設計 5）。
  - A3 のテストを書く。
  - `docs/ai-cli.md` に、検査の説明を足す。
- 完了条件：`ai verify ai-test ai-lint doc-links`

### S4 最終確認の修正（A7 の引用の認識）

- 依存：S3
- 作業：
  - A7 の実行で、作業モデルが引用をバッククォートで囲み、`citations` が `missing-file` になった。引用の先頭のバッククォートを無視する。
  - `prompts/run.md` で、引用をバッククォートで囲まないよう明示する。
  - バッククォート付きの引用を受け付けるテストを足し、`docs/ai-cli.md` に扱いを書く。
- 完了条件：`ai verify ai-test ai-lint doc-links`

## 差し戻し対応 第 1 回

### R1-1 opencode の失敗を不合格にする

- 対象：`tools/ai/src/worker.rs` の `ok` の判定、`tools/ai/tests/run.rs`、`tools/ai/tests/common/mod.rs`
- 期待する状態：`timed_out` が true、または終了コードが 0 以外のときは、`stop` の返答があり検査に合格していても `ok: false`・終了コード 1 にする。返答が取れていれば、標準出力と `report.md` には出す（SPEC 設計 6）。
- 確認方法：`ai-test` に、`stop` の返答を出したあと (a) 終了コード 0 以外で終わる偽の opencode、(b) 期限を超えて止まらない偽の opencode で、どちらも終了コード 1 になり、`report.md` に返答が残るテストを足す。
- 完了条件：`ai verify ai-test ai-lint`

### R1-2 opencode の権限をエージェントの中に置く

- 対象：`tools/ai/opencode.jsonc`、`docs/ai-cli.md`
- 期待する状態：権限の規則を `agents.ai-read` の中に置き（SPEC 設計 2）、規則が他のエージェントに及ばないようにする。あわせて `.env` の読み取りを拒否し、既定の確認が `read` の許可で上書きされないようにする（ACCEPT 第 1 回の指摘）。
- 確認方法：`opencode debug agents` で `ai-read` の規則を確かめ、`.env` の拒否が `read` の許可より前にあること。
- 完了条件：`ai verify doc-links`

## 差し戻し対応 第 2 回

### R2-1 `.env` の拒否を許可より後に置く

- 対象：`tools/ai/opencode.jsonc` の `ai-read` の規則と `tasks/active/T007-ai-run/DECISIONS.md`
- 期待する状態：`read` の `*.env` と `*.env.*` の `deny` を、`read *` の `allow` より後に置き、`.env` の読み取りが拒否される。DECISIONS に、D2 の並び順の誤りと直した内容を追記する（D2 は書き換えない）。
- 確認方法：`opencode debug agents` で `ai-read` の規則のうち、`read *.env deny` と `read *.env.* deny` が `read * allow` より後にあること。あわせて、ACCEPT 第 2 回の再現と同じ一時リポジトリでの `ai run` で、`.env` の `read` が `error` になり、返答に値が出ないこと（実際のモデルを 1 回だけ使う）。
- 完了条件：`ai verify ai-test ai-lint doc-links`
