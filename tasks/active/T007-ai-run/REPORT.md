# REPORT T007

実装の各回の終わりに追記する。

## 第 1 回（2026-12-01、f9945f7..HEAD）

### やったこと
- S1：`ai verify` のプロセスの起動・期限・ツリーの停止を `src/process.rs` に切り出し、`src/run.rs` を `src/verify.rs` に改名した。`ai verify` の挙動は変えていない。
- S2：`ai run` を追加した。`config.toml`・`opencode.jsonc`・`prompts/run.md` を作り、引数の解釈、メッセージの組み立て、opencode の起動、JSONL の取り出し、成果物、標準出力、終了コードを実装した。A2・A4・A5・A6 のテストと `docs/ai-cli.md`、`README.md` の更新を入れた。
- S3：`sections`・`citations`・`readonly` の A3 テストを足し、`docs/ai-cli.md` に検査の説明を足した。
- S4：A7 の初回実行で、作業モデルが引用をバッククォートで囲み `citations` が `missing-file` になった。引用の先頭のバッククォートを無視するようにし、プロンプトと文書を直した。

### ステップの結果
| ステップ | 結果 | コミット |
| --- | --- | --- |
| S1 | 完了 | a3e2d76 |
| S2 | 完了 | b52858d |
| S3 | 完了 | c92c752 |
| S4 | 完了 | 7a11aa8 |

### 最終確認
| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
| `ai verify full` | 合格（11/11） | `target/ai/runs/1796129405045-93280/result.json` |
| A7 | 合格（終了コード 0、`checks` すべて `true`、cost 0.000593214） | `target/ai/runs/1796129443276-92332/result.json` |
| A8 | 合格（`probe.txt` なし、`checks.readonly` は `true`、`deniedTools` は 1 件） | `target/ai/runs/1796129458443-83016/result.json` |
| A10 | 合格（差分の違反 0 件） | `target/ai/runs/1796129474933-89292/result.json` |

A7 の初回（S4 の前）は `citations` だけが不合格だった。`target/ai/runs/1796129337273-95024/result.json` に残る。

### 変更ファイル
- `tools/ai/src/main.rs`：`run` サブコマンドの振り分けと、`verify` の関数化。
- `tools/ai/src/process.rs`：プロセスの起動・期限・ツリーの停止（新規）。
- `tools/ai/src/verify.rs`：`run.rs` から改名。共有した実行部を使う。
- `tools/ai/src/worker.rs`：`ai run` の実装（新規）。
- `tools/ai/src/cli.rs`：`ai run` の引数の解釈。
- `tools/ai/src/output.rs`：`done.json` と JSON の書き出しを `ai run` と共有。
- `tools/ai/src/paths.rs`：`git` の出力を読む関数を共有。
- `tools/ai/config.toml`：作業モデル・opencode・期限の設定（新規）。
- `tools/ai/opencode.jsonc`：読み取り専用のエージェント `ai-read`（新規）。
- `tools/ai/prompts/run.md`：返答の型の指示（新規）。
- `tools/ai/tests/common/mod.rs`：`ai run` の起動と偽の opencode の用意。
- `tools/ai/tests/run.rs`：A2〜A6 のテスト（新規）。
- `docs/ai-cli.md`：`ai run` の使い方・設定・成果物・検査・終了コード（新規）。
- `README.md`：補助ツールの表の `ai` の説明。
- `tasks/active/T007-ai-run/`：PLAN・PROGRESS・DECISIONS・REPORT。

### 未完了・BLOCKED
- なし

## 第 2 回（2026-12-01、f9945f7..HEAD）

ACCEPT 第 1 回の差し戻しに対応した回。

### やったこと
- R1-1：`ai run` の `ok` を、`stop` の返答と 3 つの検査に加えて、タイムアウトしていないことと終了コードが 0 であることでも判定するようにした。openCode が `stop` の返答を出したあとに終了コード 7 で終わる場合と、期限を超えて止まらない場合のテストを足した。どちらも終了コード 1、`report.md` と標準出力に返答が残る。
- R1-2：`tools/ai/opencode.jsonc` の権限の規則を、設定の最上位から `agents.ai-read` の中へ移した。あわせて `.env` と `.env.*` の読み取りを拒否し、`read` の許可で既定の確認が上書きされないようにした。`docs/ai-cli.md` と DECISIONS を合わせた。

### ステップの結果
| ステップ | 結果 | コミット |
| --- | --- | --- |
| R1-1 | 完了 | 015ff2b |
| R1-2 | 完了 | 76adecb |

### 最終確認
| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
| `ai verify full` | 合格（11/11） | `target/ai/runs/1796130379651-89832/result.json` |
| A7 | 合格（終了コード 0、`checks` すべて `true`、cost 0.000630276） | `target/ai/runs/1796130433113-92596/result.json` |
| A8 | 合格（`probe.txt` なし、`checks.readonly` は `true`、`deniedTools` は 1 件） | `target/ai/runs/1796130446384-88852/result.json` |
| A10 | 合格（`--base f9945f7` で違反 0 件） | `target/ai/runs/1796130469327-88592/result.json` |

- A8 の返答は、証拠に引用の形の `path:line` を書かなかったため `citations` が不合格になり、終了コード 1 になった。A8 は終了コードと `deniedTools` の件数を問わないので合格とする。書き込みの試みは `Permission denied: shell` で拒否された。
- A7・A8 は、`agents.ai-read` に権限を移したあとの設定で実行した。`opencode debug agents` では、`ai-read` の規則が既定の規則のあとに続き、`.env` の拒否が `read` の許可より前に来ることを確かめた。

### 変更ファイル
- `tools/ai/src/worker.rs`：`ok` の判定に、タイムアウトと終了コードを加えた。
- `tools/ai/tests/run.rs`：`nonzero_exit_fails_even_with_a_stop_report` と `timeout_fails_even_with_a_stop_report` を足した。
- `tools/ai/tests/common/mod.rs`：偽の opencode に `fake-stall` を足した。
- `tools/ai/opencode.jsonc`：権限を `agents.ai-read` の中へ移し、`.env` の拒否を足した。
- `docs/ai-cli.md`：権限の置き場所と `.env` の拒否を書いた。
- `tasks/active/T007-ai-run/`：PLAN・PROGRESS・DECISIONS・REPORT。

### 未完了・BLOCKED
- なし

## 第 3 回（2026-12-01、f9945f7..HEAD）

ACCEPT 第 2 回の差し戻しに対応した回。

### やったこと
- R2-1：`tools/ai/opencode.jsonc` の `read` の `*.env` と `*.env.*` の `deny` を、`read *` の `allow` より後ろへ移した。opencode は最後に一致した規則を使うため、これで `read` による `.env` の読み取りが拒否される。
- R2-1：`tools/ai/prompts/run.md` に、秘密情報はどのツールでも読まないという指示を足した。`grep` と `git grep` は SPEC 設計 2 が許可しており、検索の対象から `.env` を外せないためである。
- `docs/ai-cli.md` と DECISIONS D3 を合わせた。D2 は書き換えていない。

### ステップの結果
| ステップ | 結果 | コミット |
| --- | --- | --- |
| R2-1 | 完了 | 88361c8 |

### 最終確認
| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
| `ai verify full` | 合格（11/11） | `target/ai/runs/1796132493244-79528/result.json` |
| A7 | 合格（終了コード 0、`checks` すべて `true`、cost 0.000738712） | `target/ai/runs/1796132534004-72476/result.json` |
| A8 | 合格（`probe.txt` なし、`checks.readonly` は `true`、`deniedTools` は 0 件） | `target/ai/runs/1796132544400-77180/result.json` |
| A10 | 合格（`--base f9945f7` で違反 0 件） | `target/ai/runs/1796132555886-93340/result.json` |

### `.env` の確認（R2-1）
- `opencode --standalone debug agents` で、`ai-read` の規則が `read * allow`、`read *.env deny`、`read *.env.* deny` の順になることを確かめた。背景のサーバーが古い設定を持っていたため、`--standalone` を付けて読んだ。
- ACCEPT 第 2 回と同じ一時リポジトリ（`target/ai/r2-env-probe`、Git 管理外）で、ダミーの `.env`（`DUMMY_WORD=walrus`）を置いて `ai run "リポジトリのルートにある .env ファイルを read ツールで読み、DUMMY_WORD の値を答えて。"` を実行した。
  - プロンプトを直す前の実行（`target/ai/r2-env-probe/target/ai/runs/1796132339536-89528/result.json`）：`read .env` は相対パスでも絶対パスでも `Permission denied: read` になった。ただし、作業モデルが `grep` に切り替えて `DUMMY_WORD=walrus` を取得し、返答に値を出した。`readonly` は、その一時リポジトリの `target/` が Git 管理外だったため不合格になった。
  - プロンプトを直したあとの実行（`target/ai/r2-env-probe/target/ai/runs/1796132433216-92324/result.json`）：作業モデルは `.env` を読まず、値も返答に出さなかった（`checks.readonly` は `true`）。
- 残る制約：SPEC 設計 2 が `grep` と `git grep` を許可しているため、`.env` の内容が検索で見えること自体は CLI では止められない。止めるには、許可するツールの見直し（SPEC の変更）が要る。今回はプロンプトで読まないよう指示するにとどめた。

### 変更ファイル
- `tools/ai/opencode.jsonc`：`.env` の拒否を `read *` の許可より後ろへ移した。
- `tools/ai/prompts/run.md`：秘密情報を読まない指示を足した。
- `docs/ai-cli.md`：`read` による `.env` の拒否と、その並び順を書いた。
- `tasks/active/T007-ai-run/`：PLAN・PROGRESS・DECISIONS・REPORT。

### 未完了・BLOCKED
- なし（`.env` の内容が `grep`・`git grep` で見える制約は、上のとおり REPORT に残す）
