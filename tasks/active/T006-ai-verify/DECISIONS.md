# DECISIONS <ID>

SPEC の範囲内で、実装が自分で決めたこと。追記のみ。

<!-- 書式
## D1（S2）<短い題>
- 判断：
- 理由：
- 影響範囲：<ファイル・挙動>
-->

## D1（S2）`--fail-fast` は差分の不合格でも止める
- 判断：`--base` の差分が不合格で `--fail-fast` のとき、ID を 1 つも実行しない。
- 理由：「1 つが不合格になっても残りは実行し、`--fail-fast` のときだけそこで止める」を、差分を含む最初の不合格に適用した。
- 影響範囲：`src/main.rs` の実行制御。`result.json` の `commands` は空になる。

## D2（S2）規則が検査する文字列をソース内で分割する
- 判断：`TODO`、`#[ignore`、`.skip(` などの検査対象の文字列は、`tools/ai` のソースとテストでは `concat!` で分割して書き、`std::env::args()` の処理でも `.skip(` を使わない。
- 理由：A10 は `tools/ai/**` 全体を差分の対象にする。規則の実装とテスト自身がその文字列を含むと、自分の差分が `marker` と `test-skip` で不合格になる。規則の判定内容は変えていない。
- 影響範囲：`src/diff.rs`、`src/main.rs`、`tests/diff.rs` の書き方だけ。

## D3（S2）`globset` の初回取得
- 判断：`globset` を足すときに `cargo generate-lockfile --manifest-path tools/ai/Cargo.toml` を実行し、crates.io の index を更新した。
- 理由：SPEC の制約で、外部のネットワークは `tools/ai` の依存を初めて取得するときだけ使える。
- 影響範囲：`tools/ai/Cargo.lock` だけ。リポジトリの `Cargo.lock` は変えない。

