# DECISIONS <ID>

SPEC の範囲内で、実装が自分で決めたこと。追記のみ。

## D1（S1）プロセス実行部のモジュール名

- 判断：`src/run.rs` を `src/verify.rs` に改名し、起動・期限・ツリー停止を `src/process.rs` に切り出した。`ai run` の実装は `src/worker.rs` に置く。
- 理由：SPEC 設計 3 がモジュール名の変更を認めている。`run.rs` を残すと `ai run` の実装と紛らわしい。
- 影響範囲：`src/main.rs`、`src/output.rs`、`src/verify.rs`。`ai verify` の挙動は変えない。

## D2（R1-2）権限の置き場所と `.env` の拒否

- 判断：`tools/ai/opencode.jsonc` の権限の規則を、設定の最上位から `agents.ai-read` の中へ移した。あわせて `read` の `*.env` と `*.env.*` を `deny` にし、許可の `read` より前へ置いた。
- 理由：SPEC 設計 2 は、規則をエージェントに定義するとしている。最上位に置くと、opencode の既定の規則を上書きする範囲が他のエージェントにも及ぶ。`read` を `*` で許可すると、opencode の既定にある `*.env` の確認が上書きされる（ACCEPT 第 1 回の指摘）。
- 影響範囲：`tools/ai/opencode.jsonc` と `docs/ai-cli.md`。`opencode debug agents` では、`ai-read` の規則が既定の規則のあとに続き、`.env` の拒否が許可より前に来ることを確かめた。`ai run` の引数・成果物・終了コードは変えない。

<!-- 書式
## D1（S2）<短い題>
- 判断：
- 理由：
- 影響範囲：<ファイル・挙動>
-->
