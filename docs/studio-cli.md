# ScriptSaber Studio CLI

Studio CLI で 1 個の UTF-8 `.scriptsaber` を開き、編集中の本文を検査し、処理途中の形状を確認できます。編集中の本文と最後に保存した本文、カーソルと形状の停止位置は別のセッションに引き継げます。Windows x64 では `scriptsaber-studio.exe` 単体で実行できます。[ScriptSaber Studio の完成像](studio-vision.md)

## Windows x64 用にビルドする

リポジトリのルートで、Rust 1.88 以降の Windows MSVC ツールチェーンを使ってビルドします。

```powershell
$previousRustFlags = $env:RUSTFLAGS
try {
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    cargo build --locked --manifest-path tools/Studio/Cargo.toml --target-dir target --target x86_64-pc-windows-msvc --release
} finally {
    $env:RUSTFLAGS = $previousRustFlags
}
```

生成された `target\x86_64-pc-windows-msvc\release\scriptsaber-studio.exe` を使用します。別の PC に配布するときは、この exe をコピーします。

## 編集状態を書き出す

リポジトリのルートでサンプルを作業用にコピーし、CLI で開きます。配布された exe を使う場合は `$studio` をその実行ファイルのパスに設定します。

```powershell
$studio = '.\target\x86_64-pc-windows-msvc\release\scriptsaber-studio.exe'
New-Item -ItemType Directory -Force target | Out-Null
Copy-Item examples\green-prism.scriptsaber target\studio-working.scriptsaber
& $studio open target\studio-working.scriptsaber
```

起動後は標準入力で 1 行ずつコマンドを実行します。`replace` には現在の本文として取り込むファイルを指定します。コマンドの後ろ全体をパスとして読むので、空白を含むパスもそのまま入力できます。

```text
replace examples\blade-and-handle.scriptsaber
cursor 2 1
status
dump target\studio-session.toml
quit
```

`replace` はカーソルを 1 行 1 列に戻し、本文が変わった場合は形状の停止位置も 0 に戻します。`cursor` の行と列は 1 始まりで、列は Unicode スカラー値で数えます。先頭 BOM は本文に保持し、先頭行の列には含めません。`status` はファイル名、保存先、カーソル、保存した本文との差分の有無、形状の停止番号 `stop` を JSON で出力します。`show` は編集中の本文を、引数なしの `dump` はコピーして共有できる TOML を標準出力に出します。

## 保存前に編集中の本文を検査する

`open` または `restore` で始めたセッションで `check` を実行すると、編集中の本文を PC 版 Mod と同じ `scriptsaber-core` で検査します。次の例では Etched Saber の作例を取り込み、保存前に確認します。

```text
replace examples\design\etched-saber.scriptsaber
check
```

成功時は、`delete` などの処理を終えて残ったメッシュ名を、作成された順に JSON で標準出力に出します。

```json
{"meshes":["blade.body","blade.rib","grip.handle","grip.collar"]}
```

失敗時は、最初の診断を標準エラー出力に `studio: 行:列: 理由` の形式で表示します。行と列は `cursor` と同じ数え方です。対話中は、本文を修正したファイルを `replace` で取り込み、もう一度 `check` できます。`check` は本文、カーソル、形状の停止位置を保持します。ファイルに反映するには `save` を実行します。

## 形状の呼び出しを一つずつたどる

`steps` は `blade` と `grip` 内の断面・メッシュの呼び出しと `delete` を実行順に表示します。連結された呼び出しにも一つずつ番号が付きます。標準出力の JSON の `steps` 配列に、停止番号 `stop`、呼び出し名 `operation`、`blade.guide` のような対象名 `target`、呼び出し名の `line` と `column` が入ります。

`step` は次の呼び出しまで進み、`step N` は番号を指定して移動します。`step 0` は最初の呼び出しより前に戻ります。どちらも移動後の状態を JSON で出力します。カーソルは独立して操作できます。最終位置で引数なしの `step` を実行した場合と、存在しない番号を指定した場合はエラーになり、停止位置は保持されます。`steps` と `step` は編集中の本文全体を検査し、不正な本文では `check` と同じ最初の診断を返します。

```text
replace examples\design\etched-saber.scriptsaber
steps
step 6
step
step 13
step
step 0
```

この作例では停止 6 が断面の `close`、停止 7 が先端倍率 0.15 の `extrude` です。停止 13 では `blade.guide` があり、停止 14 の `delete` で消えます。

| `step` の出力 | 内容 |
| --- | --- |
| `stop`、`total` | 現在の停止番号、呼び出しの総数 |
| `call` | `steps` と同じ呼び出し情報。停止 0 は `null` |
| `meshes` | その時点で残っているメッシュの名前と寸法。`endScale` は押し出しの先端倍率 |
| `sections` | その時点までの断面の名前と寸法。`points` はサンプリングされた輪郭の点数、`closed` は輪郭を閉じたかどうか |

寸法の単位はミリメートルです。`boundsMm` は最小座標と最大座標の組、`sizeMm` は各軸の長さです。メッシュは移動を反映したセイバー座標の X・Y・Z、断面は X・Y の順に表示します。

## 停止中の形を PNG にする

Etched Saber を開き、次のコマンドを入力します。`render` には新しいファイル名を指定します。二枚の PNG を同じ構図で見比べると、停止 13 で刃を覆っていた箱形の `blade.guide` が消え、停止 14 では先細りの刃と細いリブが見えます。部品の色は形状を識別するためのものです。

```text
step 13
render target\with-guide.png
step
render target\without-guide.png
```

形状が画面の外へ出た場合は、見える範囲を描きます。表示するメッシュ頂点・輪郭・制御点のいずれかの座標が ±1,000,000 m を超える場合や、メッシュの描画量が上限を超える場合は、画像出力を中止して理由を返します。

## 断面の制御点を動かして戻す

PowerShell で作例を開きます。

```powershell
& $studio open examples\design\etched-saber.scriptsaber
```

停止 4 では、刃の断面に最初の三次ベジェ曲線が加わっています。PNG の左にメッシュ、右に XY 断面が表示されます。断面の格子は一目盛り 10 mm で、橙色のひし形がベジェ制御点です。`controls` で表示の版、停止番号、制御点の役割と座標を確認してから、左側の制御点を動かします。

```text
step 4
controls
render target\section-before.png
begin-drag 1 1 4 4 control1
preview-drag 1 1 -12 8
render target\section-draft.png
commit-edit 1 1
undo 3
render target\section-undo.png
```

`begin-drag` の引数は順に、確定している本文の版、表示中の版、表示中の停止番号、制御点を作った操作の停止番号、制御点の役割です。操作を始めると編集 ID が返ります。`preview-drag` にその ID、更新の順序番号、移動先の X・Y（mm）を渡すと、次の `render` にドラフトが反映されます。この例では X が −15 mm から −12 mm に移り、Y は 8 mm のままです。複数回動かすときは同じ ID で順序番号を増やし、毎回、移動先の絶対座標を指定します。ある軸に `-` を指定すると、途中でその軸を動かしていても、ドラッグ開始時の値に戻ります。

`commit-edit` に編集 ID と最後の順序番号を渡すと、一連の移動が本文の一回の編集として確定します。`undo` と `redo` には直前の応答または `status` にある確定版の `revision` を渡します。途中で取り消すには `cancel-edit` に編集 ID を渡します。`save` は確定した本文を保存します。編集中のセッションを `dump` するには、先に移動を確定するか取り消してください。

## 復元して保存する

共有された TOML は UTF-8 でファイルに保存して復元します。`restore` は TOML 内の本文からセッションを作るので、作成元のファイルは不要です。復元したセッションは本文の版 1、空の Undo・Redo 履歴から始まります。`--source` に指定した既存ファイルまたは新規ファイルが `save` の書き込み先になり、`save` が成功した時点で保存済み本文が更新されます。

```powershell
& $studio restore target\studio-session.toml --source target\studio-working.scriptsaber
```

```text
show
save
dump target\studio-after-save.toml
quit
```

`--source` を省略したセッションでも本文の確認や書き出しができます。`help` は利用できるコマンドを表示します。コマンドをパイプで実行した場合は、エラーが起きた時点で終了コード `1` を返します。

状態ファイルの `[document]` にはファイル名と `saved`、`current` の参照、`[cursor]` には行と列、`[sources]` には参照された本文が入ります。本文が同じなら 1 件を共有します。本文は複数行の文字列で出力します。CRLF は CR を `\r` として表し、LF は実際の改行として残します。

停止位置 0 で `dump` すると従来と同じ v1 の TOML が出力されます。v1 から復元した場合も停止位置は 0 です。停止位置 1 以降では `[execution]` に `stop` を記録する v2 が出力されます。v2 を復元すると、状態ファイル内の編集中の本文で停止番号を検証し、その位置から次の `step` を実行できます。

## テスト

```powershell
cargo test --locked --manifest-path tools/Studio/Cargo.toml --target-dir target
```
