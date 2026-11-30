# PROGRESS T001

このファイルは上書きで更新する。これだけ読めば、新しいセッションで再開できる状態に保つ。

- 状態：実装中
- 次にやること：S3 を開始する

| ステップ | 状態 | コミット | メモ |
| --- | --- | --- | --- |
| S1 | 完了 | 25b7580 | `core-test`、`core-lint` 合格。`box_saber` 13 passed、`extrude` 4 passed |
| S2 | 完了 | (このコミット) | `web-test`、`web-harness` 合格（`runId` b86b8dff-e4e4-4c27-bbfd-616f44d0ab79、75 ゲート・46 画像、失敗ゲート 0）。`b2`/`B2`/`b3`/`B3` の検索は 0 行 |
| S3 | 未着手 | | |

状態は「未着手」「作業中」「完了」「BLOCKED（B 番号）」のいずれか。

## 基点コミットの集計

- 必須ゲート数（`requiredGates`）：75
- 必須画像数（`requiredImages`）：46

基点コミットの `run.mjs` と同じ `screenshotTargets`・`requiredGates` の組み立てを node で評価して数えた（重複なし）。

## 再開時の注意

なし。
