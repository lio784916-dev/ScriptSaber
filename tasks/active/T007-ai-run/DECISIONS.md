# DECISIONS <ID>

SPEC の範囲内で、実装が自分で決めたこと。追記のみ。

## D1（S1）プロセス実行部のモジュール名

- 判断：`src/run.rs` を `src/verify.rs` に改名し、起動・期限・ツリー停止を `src/process.rs` に切り出した。`ai run` の実装は `src/worker.rs` に置く。
- 理由：SPEC 設計 3 がモジュール名の変更を認めている。`run.rs` を残すと `ai run` の実装と紛らわしい。
- 影響範囲：`src/main.rs`、`src/output.rs`、`src/verify.rs`。`ai verify` の挙動は変えない。

<!-- 書式
## D1（S2）<短い題>
- 判断：
- 理由：
- 影響範囲：<ファイル・挙動>
-->
