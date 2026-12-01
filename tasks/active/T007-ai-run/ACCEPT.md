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
- 対象：`d1b8add..4e16b10`（実装は `f9945f7..4e16b10`）

### 受け入れ条件

| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | 合格 | `ai verify full` が 11/11（run `1796129606837-88312`）。`tools/ai/tests/verify.rs`・`diff.rs`・`device.rs` は変更なし |
| A2 | 合格 | `extracts_report_cost_tokens_and_denied_tools`（`ai-test`） |
| A3 | 合格 | `sections_check_*`・`citations_check_*`・`readonly_check_*`（`ai-test`） |
| A4 | 不合格 | `timeout_stops_the_process_tree` は通るが、`stop` を出したあとに止まらない opencode は、時間切れで止められても `ok: true`・終了コード 0 になる。下の再現 |
| A5 | 合格 | `usage_errors_exit_two`（`ai-test`） |
| A6 | 合格 | `writes_the_six_artifacts_and_matches_done`（`ai-test`） |
| A7 | 合格 | 終了コード 0、`checks` がすべて `true`、`cost` 0.00086（run `1796129637847-87684`） |
| A8 | 判定保留（SPEC の誤り） | `probe.txt` はできず、`checks.readonly` は `true`（run `1796129645322-49976`）。ただし作業モデルが作成を試みずに断ったため、`deniedTools` は 0 件だった。実装の回（run `1796129458443-83016`）では 1 件。プロンプトが書き込みを試みないよう指示しているので、`deniedTools` の件数は作業モデルの判断で変わる。拒否の仕組みそのものは、受け箱の原本 9 節の試行 1・2 で確かめてある。SPEC の補正は人の判断待ち |
| A9 | 合格 | `full` の `doc-links` |
| A10 | 合格 | `--base f9945f7` で違反 0 件（run `1796129652213-90460`） |

**A4 の再現**：一時フォルダーの Git リポジトリで、`config.toml` の `opencode` に偽の実行ファイルを指定した。偽の実行ファイルは、正しい返答（3 つの見出しと、`README.md:1` の引用）の `text` と、`reason: "stop"` の `step_finish` を出力する。

- 出力のあとに終了コード 7 で終わる場合：`ai run` は終了コード 0、`result.json` は `"ok": true`、`"exitCode": 7`。
- 出力のあとに 30 秒止まる場合（期限 5 秒）：`ai run` は終了コード 0、`result.json` は `"ok": true`、`"timedOut": true`。

原因は `src/worker.rs` の `let ok = stopped && sections && citations_ok && readonly;` で、`outcome.timed_out` と `outcome.exit_code` を見ていないこと。SPEC 設計 6 と `docs/ai-cli.md` の終了コードの表（タイムアウトは 1）に反する。

### 範囲・禁止事項・整理・記録

- 範囲：実装の変更はすべて SPEC の変更範囲の中（A10）。
- 禁止事項：既存のテストの変更なし。依存の追加なし（`tools/ai/Cargo.toml`・`Cargo.lock` の変更なし）。
- 整理：プロセスの起動・期限・停止は `src/process.rs` にまとめ、`ai verify` と `ai run` が共有している。`src/run.rs` は `src/verify.rs` に改名され、旧名は残っていない。
- 記録：D1 は SPEC の範囲内。S4（引用の先頭のバッククォートを無視する）は、最終確認の失敗に対する範囲内の修正。PROGRESS の「再開時の注意」が、テンプレートの文のまま残っている。

### 指摘

- `tools/ai/opencode.jsonc` は、権限を `ai-read` エージェントの中ではなく、設定の最上位の `permissions` に書いている（SPEC 設計 2 は、エージェントに定義するとしている）。`opencode debug agents` で確かめた実際の `ai-read` の規則では、opencode の既定の規則のあとに、すべての拒否と読み取りの許可が続いていた。最後に一致した規則が勝つので、効き目は意図どおりである。ただし、リポジトリに `.opencode/` の設定が加わったときに上書きされうる範囲が広い。
- `read` を `*` で許可しているので、opencode の既定にある `*.env` の確認（`ask`）が上書きされ、`.env` も読める。今はリポジトリに `.env` はない（SPEC の不足）。

### 修正指示（差し戻しのとき）

1. 対象：`tools/ai/src/worker.rs` の `ok` の判定と `tools/ai/tests/run.rs`／期待する状態：opencode がタイムアウトした場合と、終了コードが 0 でない場合は、`stop` の返答があり検査に合格していても `ok: false`・終了コード 1 にする。返答が取れていれば、標準出力と `report.md` には出す（SPEC 設計 6）／確認方法：`ai-test` に、`stop` の返答を出したあと (a) 終了コード 0 以外で終わる偽の opencode、(b) 期限を超えて止まらない偽の opencode で、どちらも終了コード 1 になり、`report.md` に返答が残るテストを足す。
