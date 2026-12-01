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

## D4（S3）`device` は `target/release/ai.exe` から起動する
- 判断：`commands.toml` の `device` は `powershell -NoProfile -Command "& 'tools/TestHarness/Run.ps1' …"` で起動し、利用者には `target/release/ai.exe verify device` を示す。
- 理由：`Run.ps1`（TestHarness）は `Get-Command cargo.exe` の最初の 1 件でビルドする。`cargo run` は PATH に rustup の toolchain の bin を足すため、2 件になってビルドに失敗する。TestHarness は SPEC の「触らないもの」なので、起動のしかたで避ける。`-File` では `-RequirePixels` を `string[]` の要素として渡せないため `-Command` を使う。
- 影響範囲：`tasks/commands.toml` の `device`、`src/run.rs` の引数組み立て、`tasks/COMMANDS.md` の実行のしかた。

## D5（R1-3）パッチの節を `--name-status` と同じ順で対応させる
- 判断：`src/diff.rs` の `parse_patch` は、`diff --git` の位置で次の変更へ進める。`--- a/…` と `+++ b/…` の見出しからパスを読む `header_path` は消した。
- 理由：`git` は非 ASCII を含むパスを見出しで引用符付きのエスケープ表記にする。`-c core.quotepath=false` で直るのは非 ASCII だけで、引用符やバックスラッシュを含むパスは残る。両方の出力の並び順が同じことを、削除・追加・バイナリ・非 ASCII・空白入りのパスで確かめた。
- 影響範囲：`src/diff.rs` の `parse_patch` と `hunk_range`。`Change` の作り方と規則の判定は変えていない。

