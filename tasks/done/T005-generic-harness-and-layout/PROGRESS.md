# PROGRESS T005

このファイルは上書きで更新する。これだけ読めば、新しいセッションで再開できる状態に保つ。

- 状態：受け入れ待ち（未着手 / 実装中 / 受け入れ待ち / 差し戻し対応中）
- 次にやること：受け入れセッションが ACCEPT を書く

| ステップ | 状態 | コミット | メモ |
| --- | --- | --- | --- |
| S1 | 完了 | a0705de | コアから期待値を組み立てる |
| S2 | 完了 | a7e4cc9 | 部品の存在・形状・配置 |
| S3 | 完了 | 2b69128 | 材質・`on frame` の色・画素・CLI |
| S4 | 完了 | 79ae19a | 表面設定 |
| S5 | 完了 | 2f4b8b5 | 縞の画素判定 |
| S6 | 完了 | 675dac3 | PowerShell の結果検査と文書 |
| S7 | 完了 | 9fae703 | 実機 D1〜D7（移動前の配置） |
| S8 | 完了 | d171db6, 24eeb8c, 2133f78 | 製品 Mod を `mod/ScriptSaber` へ |
| S9 | 完了 | 2e088bf | TestHarness と InteropSmoke を `mod/` へ |
| S10 | 完了 | 55f79c1 | C# の出力を `target/dotnet` へ |
| S11 | 完了 | 867143d | Cargo の出力を `target/` へ |
| S12 | 完了 | c4722c2 | WASM の出力を `target/wasm` へ |
| S13 | 完了 | REPORT と同じコミット | 実機 D1〜D7 と A9〜A12（新しい配置） |

状態は「未着手」「作業中」「完了」「BLOCKED（B 番号）」のいずれか。

## 再開時の注意

最終確認と実機の結果は REPORT.md にある。実機の `runId` は REPORT の表にすべて記録した（S7 と S13）。BLOCKED はない。実装中に、`examples/etched-saber.scriptsaber` の作業ツリーだけが CRLF になっていたため、コミット済みの LF へ戻した（内容の差分はない）。
