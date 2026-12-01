# DECISIONS T008

SPEC の範囲内で、実装が自分で決めたこと。追記のみ。

## D1（S2）変更がないときの `diffStat`

- 判断：`diffStat` を `null` にする。
- 理由：SPEC は変更がないとき `branch` と `commit` を `null` と定めるが、`diffStat` は定めていない。基点とコミットの差分が存在しないため `null` が自然である。
- 影響範囲：`result.json` の `diffStat`。

## D2（S2）起動以外の失敗でも worktree とブランチを消す

- 判断：worktree を作ったあとに処理が失敗したら（コミットの失敗など）、worktree とブランチを消して終了コード 2 にする。worktree を消せなかった場合だけ残す。
- 理由：SPEC が明示するのは opencode を起動できなかった場合だけだが、中途半端な worktree とブランチを残さない方が、次の実行の邪魔にならない。
- 影響範囲：`tools/ai/src/write.rs` の `Worktree`。
