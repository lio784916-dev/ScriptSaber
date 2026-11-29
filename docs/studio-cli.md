# ScriptSaber Studio CLI

Studio CLI で 1 個の UTF-8 `.scriptsaber` や内蔵作例を開き、未保存の本文を編集できます。書きかけでも補完と診断を使い、評価できた形、左右の姿勢と速度による色変化をシーン JSON と PNG で確認できます。本文、カーソル、停止位置、描画・実行設定は TOML で引き継げます。Windows x64 では `scriptsaber-studio.exe` 単体で実行できます。[ScriptSaber Studio の完成像](studio-vision.md)

## Windows x64 用にビルドする

リポジトリのルートで、Rust 1.88 以降の Windows MSVC ツールチェーンを使ってビルドします。

```powershell
$previousRustFlags = $env:RUSTFLAGS
try {
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    cargo build --locked --manifest-path tools/Studio/Cargo.toml -p scriptsaber-studio --target-dir target --target x86_64-pc-windows-msvc --release
} finally {
    $env:RUSTFLAGS = $previousRustFlags
}
```

生成された `target\x86_64-pc-windows-msvc\release\scriptsaber-studio.exe` を使用します。別の PC に配布するときはこの exe をコピーします。配布用の配置先は `target\studio-windows-x64\scriptsaber-studio.exe` です。

### Engine の WASM ビルドを確認する

CLI と共通の `studio-engine` をリポジトリのルートからビルドします。Engine、`scriptsaber-core` および Engine のシリアライズ用ライブラリが対象です。CLI のファイル処理と CPU 描画はネイティブの実行ファイルに入ります。

```powershell
rustup target add wasm32-unknown-unknown
$previousRustFlags = $env:RUSTFLAGS
try {
    $env:RUSTFLAGS = '-D warnings'
    cargo build --locked --manifest-path tools/Studio/Cargo.toml -p studio-engine --target-dir target --target wasm32-unknown-unknown
} finally {
    $env:RUSTFLAGS = $previousRustFlags
}
```

WASM ビルドは GUI の接続に使うライブラリです。ブラウザーで使う画面と配布は次の開発段階で実装します。[公式 Studio の配布と実装順序](development-roadmap.md#公式-studio-の配布と実装順序)

## 内蔵作例から始める

リポジトリの作例ファイルが手元にない場合も、配布用 exe 一つで一覧表示と読み込みができます。`examples` と `example NAME` は起動時とセッション内のどちらでも使えます。

```powershell
$studio = '.\target\studio-windows-x64\scriptsaber-studio.exe'
& $studio examples
& $studio example green-prism
```

`examples` は `green-prism`、`blade-and-handle`、`etched-saber` などの名前を JSON で返します。セッション内の `example NAME` は新しい文書を開き、表示設定を引き継ぎます。前の文書の保存先と編集履歴はそこで終了します。

内蔵作例から作ったセイバーを保存するときは、まずセッションで `dump target\my-saber.toml` を実行して終了します。次のように新しい `.scriptsaber` を保存先に指定して復元します。編集済みの本文が `save` でそのファイルに書き出されます。

```powershell
'save' | & $studio restore target\my-saber.toml --source target\my-saber.scriptsaber
```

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

`replace` はカーソルを 1 行 1 列に戻します。`cursor` の行と列は 1 始まりで、列は Unicode スカラー値で数えます。先頭 BOM は本文に保持し、先頭行の列には含めません。`status` はファイル名、保存先、カーソル、保存済み本文との差分の有無を JSON で出力します。`revision` は確定本文の版、`displayedStop` は表示中の版と停止位置です。`show` は確定本文を、引数なしの `dump` は共有できる TOML を標準出力に出します。

## 本文の範囲をまとめて置換する

`replace-text BASE_REVISION JSON_ARRAY` に、`status.revision` の値と、`start`、`end`、`text` を持つオブジェクトの配列を 1 行で渡します。挿入には `start` と `end` に同じ値、削除には `text` に空文字列を指定します。改行や引用符は JSON としてエスケープします。

各範囲は置換前の同じ本文に対する 0 始まりの半開 UTF-8 バイト範囲 `[start, end)` です。先頭 BOM と CRLF もバイト数に含みます。版の不一致、本文の範囲外、文字の途中、範囲の重複、同じ位置への複数の挿入はコマンド全体のエラーになります。すべての置換が通れば一件の編集として確定し、カーソルを置換に沿って移すか、有効な位置へ収めます。無変更の置換は版と履歴を保持します。`replace` と制御点編集も同じ履歴に入り、`undo BASE_REVISION` と `redo BASE_REVISION` で一件ずつ戻したり進めたりできます。

## 保存前に編集中の本文を検査する

`open`、`restore`、`example` で始めたセッションで `check` を実行すると、編集中の本文を PC 版 Mod と同じ `scriptsaber-core` で検査します。次の例では Etched Saber の作例を取り込み、保存前に確認します。

```text
replace examples\design\etched-saber.scriptsaber
check
```

成功時は、`delete` などの処理を終えて残ったメッシュ名を、作成された順に JSON で標準出力に出します。

```json
{"meshes":["blade.body","blade.rib","grip.handle","grip.collar"]}
```

`check` は確定本文全体を厳格に検査します。失敗時は、最初の診断を標準エラー出力に `studio: 行:列: 理由` の形式で表示します。行と列は `cursor` と同じ数え方です。対話中は `replace-text` または `replace` で修正して再試行できます。`check` は本文、カーソル、形状の停止位置を保持します。ファイルに反映するには `save` を実行します。

## 書きかけの本文を診断・補完する

`diagnostics` は編集中の版に対する JSON を返します。ドラッグのドラフトがあれば、その版を対象にします。診断の `start` と `end` は UTF-8 バイト範囲で、`line`、`column`、`message` も入ります。同じスコープと判断できる次の宣言から解析を続け、独立した問題も報告します。`declarations` の `range` と `expression` から名前と式の範囲を、`references` の `range` と `declaration` から使用箇所と参照先をたどれます。宣言には型、次元、スコープも付きます。

`complete [BYTE_OFFSET]` は指定した UTF-8 バイト位置で、引数を省略するとカーソル位置で補完します。`candidates` には候補名 `label`、挿入文字列 `insertText`、置換範囲 `replacement`、種類 `kind`、型と次元が入ります。たとえば閉じた断面の `section.` では `extrude`、`.material(` ではその位置で参照できる `Material`、`delete ` では生存中のメッシュが候補になります。数値入力では次元に合う単位も候補になり、長さなら `mm`、`cm`、`m` が使えます。

組み込み操作の引数を入力中は、`signature` に操作名、0 始まりの `activeParameter`、引数名、型・次元、指定形式と値域などが入ります。たとえば `cubicTo` の座標成分は長さ、`light` の角度は角度の次元を持ちます。`range` の `minInclusive` と `maxInclusive` は端点を含むかを表し、発光倍率は `0..=8`、`endScale` は `0 < endScale <= 1` です。補完で得た範囲を使うときは、応答の `revision` が対象の本文と一致していることを確認します。

## 形状の呼び出しを一つずつたどる

`steps` は表示中の版で評価できた `blade` と `grip` 内の断面・メッシュの呼び出しと `delete` を実行順に表示します。連結された呼び出しにも一つずつ番号が付きます。標準出力の JSON の `steps` 配列に、停止番号 `stop`、呼び出し名 `operation`、`blade.guide` のような対象名 `target`、呼び出し名の `line` と `column`、名前と呼び出し全体のバイト範囲 `nameSpan` と `callSpan` が入ります。

`step` は表示中の版の次の呼び出しまで進み、`step N` は同じ版で番号を指定して移動します。`step 0` は最初の呼び出しより前の場面です。どちらも移動後の状態を JSON で出力します。カーソルは独立して操作できます。評価範囲を超える移動はエラーになり、停止位置は保持されます。途中で評価が止まった版では、その理由も示します。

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

本文を変更すると、置換で移動した範囲と操作の役割から同じ停止先を探します。操作が消えたり候補が複数になったりすると、`stopResetReason` を返して停止 0 に戻ります。書きかけで確定できない間は停止要求を保ち、編集中の版で最後に成功した操作までを表示します。要求が停止 0 のときや、成功した操作で表示する部品がなくなったときも、その場面を表示できます。

停止要求があり、現在の本文の最初の操作から評価できない場合は、直前の表示を読み取り専用で保ちます。`status.displayedStop`、`controls`、`render` の `revision` と `stop` は表示中の版と停止番号です。必要に応じて `requestedStop` と `requestedRevision` に停止要求が、`evaluationStopped` に評価が止まった版・範囲・理由と該当操作が入ります。旧版表示中は `stale` と `readOnly` が `true` になります。`render` はその表示の PNG を保存し、`step` は旧版だけを進めます。診断と補完は編集中の版を参照し、修正で元の停止要求まで評価できると現在版の表示に戻ります。

## 停止中の形を PNG にする

Etched Saber を開き、次のコマンドを入力します。`render` には新しいファイル名を指定します。二枚の PNG を同じ構図で見比べると、停止 13 で刃を覆っていた箱形の `blade.guide` が消え、停止 14 では先細りの刃と細いリブが見えます。各部品を表示時点の基本色で描き、`frame on` のときは左右それぞれの更新色を反映します。

```text
step 13
render target\with-guide.png
step
render target\without-guide.png
```

形状が画面の外へ出た場合は、見える範囲を描きます。表示するメッシュ頂点・輪郭・制御点のいずれかの座標が ±1,000,000 m を超える場合や、メッシュの描画量が上限を超える場合は、画像出力を中止して理由を返します。

## カメラ、左右の姿勢、フレーム入力を設定する

| コマンド | 動作 |
| --- | --- |
| `camera [get\|reset]` | 現在のカメラを読むか既定値へ戻す。引数なしは `get` |
| `camera set YAW PITCH ROLL DISTANCE_M [TARGET_X_M TARGET_Y_M TARGET_Z_M]` | カメラの向き、距離と注視点を設定する。注視点の省略時は現在の値を使う |
| `pose SIDE [get\|reset]` | 片側の姿勢を読むか既定値へ戻す。`reset` 後もその手の速度は保持する |
| `pose SIDE set VISIBLE X_M Y_M Z_M RX_DEG RY_DEG RZ_DEG` | 片側の表示、セイバーの位置と回転を設定する。`VISIBLE` は `true` または `false` |
| `speed SIDE [get\|reset\|MPS]` | 片側の `saber.speed` を読むか m/s で設定する。`reset` で 0 に戻す |
| `frame [get\|on\|off\|reset]` | `on frame` の適用を読む、有効にする、無効にする。`reset` で既定値の `off` に戻す |
| `scene` | 現在の描画シーンを JSON で取得する |

`SIDE` は `left` または `right` です。`pose`、`speed`、`frame` の省略可能な動作引数は、指定しなければ `get` になります。数値は小数点を `.` で指定します。角度は度で −360〜360、注視点と位置の各軸は m で ±1,000,000、カメラ距離は 0.01〜1,000,000 m です。速度は単精度で表現できる有限の非負値を指定します。値が範囲外なら設定は適用されません。設定は本文編集、Undo・Redo、ステップ移動を通して保持されます。

既定のカメラは `(0, 0, 0.3)` m を向き、yaw 約 18.435°、pitch 約 26.565°、roll 0°、距離 1 m です。左右とも表示し、左を `(0, 0.12, 0)` m、右を `(0, −0.12, 0)` m に置きます。左右の回転と速度は 0 です。フレームを有効にすると、表示中のソースと停止位置で利用できるプログラムを左右の速度で独立に評価します。

### シーン JSON と PNG の座標・色

- `source` は表示中と編集中の版、停止位置とその要求を示します。`highlight` は現在の停止に対応する操作です。`evaluationStopped` には現在の編集の評価が止まった理由を示します。ソース範囲は指定された版の 0 始まりの半開 UTF-8 バイト範囲です。
- `camera` と `hands.left.pose` / `hands.right.pose` は構図・配置・表示・速度を示します。`meshes` は手ごとの描画対象です。`positionsM` はセイバー座標の m、`normals` は同じ座標系の単位ベクトル、`uvs` は無次元、`indices` は頂点配列への 0 始まりの三角形インデックスです。XY が断面、+Z が刃先方向です。姿勢はセイバー座標の X、Y、Z の順に回転し、プレビュー空間で位置を加えます。非表示の手のメッシュと解析結果も JSON で確認できます。
- `baseColorSrgb` と `frameColorSrgb` は RGB 各 0〜255 の sRGB 色です。`colorSrgb` がその手の描画で使う色です。フレームで更新がなければ基本色を使います。片手のフレーム評価に失敗した場合は、その手の `frameError` に理由が入り、基本色で描画します。`emission` は発光倍率です。
- `surface` の縞は UV 軸と UV 一単位当たりの繰り返し回数、3D ノイズはセイバー座標での格子間隔 `scaleM`、`seed`、色倍率の範囲を持ちます。法線摂動の `heightM` は m です。MatCap 灯の `direction` は視点座標の単位ベクトルで、+X が右、+Y が上、+Z が視点方向です。`cosWidth` は角度幅の余弦、`intensity` は強度です。材質の色も sRGB のバイト値です。CPU PNG は形状、配置、基本色とフレーム色を確認するための描画です。縞・ノイズ・法線摂動・MatCap と発光表現の描画は WebGL2 の実装範囲です。
- `section` はセイバー座標の XY 輪郭を m で保持し、制御点の位置、編集可能範囲、操作の由来を含みます。PNG の左は左右のメッシュを描く正投影、右は固定の XY 断面です。左では注視点がパネル中央になり、距離 1 m で 660 px/m、距離を増やすと縮小します。右の格子は 10 mm 間隔で、カメラと左右の姿勢の変更から独立しています。

### Etched Saber の左右色と TOML 復元を試す

PowerShell で、ビルド済みまたは配布用 exe のパスを指定して実行します。作例は exe から読み込みます。作業フォルダーを試行ごとに作るので、既存の PNG を上書きせずに繰り返せます。

```powershell
$studio = (Resolve-Path '.\target\studio-windows-x64\scriptsaber-studio.exe').Path
$work = Join-Path (Get-Location).Path ('target\studio-view-' + [Guid]::NewGuid().ToString('N'))
$utf8 = [Text.UTF8Encoding]::new($false)
New-Item -ItemType Directory -Force $work | Out-Null
Push-Location $work
try {
    $reply = @(
        'step 21'
        'camera set 15 25 6 1.1 0 0 0.32'
        'pose left set true 0 0.12 0 0 0 0'
        'pose right set true 0 -0.12 0 0 0 8'
        'speed left 0'
        'speed right 8'
        'frame on'
        'scene'
        'render etched.png'
        'dump etched.toml'
    ) | & $studio example etched-saber
    if ($LASTEXITCODE -ne 0) { throw 'Etched Saber commands failed' }
    [IO.File]::WriteAllText((Join-Path $work 'scene.json'), $reply[-2], $utf8)
    $scene = $reply[-2] | ConvertFrom-Json
    foreach ($side in @('left', 'right')) {
        $rib = $scene.hands.$side.meshes | Where-Object { $_.name -eq 'blade.rib' }
        [PSCustomObject]@{ Side = $side; ColorSrgb = $rib.colorSrgb -join ',' }
    }
    'render restored.png' | & $studio restore etched.toml | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Restore failed' }
    if ((Get-FileHash etched.png).Hash -ne (Get-FileHash restored.png).Hash) {
        throw 'Restored PNG differs'
    }
} finally {
    Pop-Location
}
```

停止 21 の `blade.rib` は左が `39,93,136`、右が `128,232,242` になります。作業フォルダーの `scene.json` と `etched.png` で確認できます。`etched.toml` から作例ファイルを使わずに復元し、`restored.png` と最初の画像の SHA-256 を照合します。

## 断面の制御点を動かして戻す

PowerShell で作例を開きます。

```powershell
& $studio open examples\design\etched-saber.scriptsaber
```

停止 4 では、刃の断面に最初の三次ベジェ曲線が加わっています。PNG の左にメッシュ、右に XY 断面が表示されます。断面の格子は一目盛り 10 mm で、橙色のひし形がベジェ制御点です。開いた直後の新規セッションで、`controls` の表示の版、停止番号、制御点の役割と座標を確認してから、左側の制御点を動かします。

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

`controls` の `provenance` には X、Y の順に座標の由来が入ります。引数に直接書いた数値には `editable` に符号付きの数値部分の範囲と元の単位が付きます。計算式や名前の参照では `expression` と、名前を使った箇所 `references[].reference`、参照先 `references[].binding` をたどれます。編集できない軸を含めて座標を指定すると更新全体がエラーになります。もう一方だけを編集するには、編集できない軸に `-` を渡します。本文の別の箇所に診断があっても、対象の制御点で編集条件を満たせば移動を確定できます。ドラッグ中に別の本文編集が確定すると、前の編集 ID は無効になります。

## AI に状態を渡し、回答を貼り付ける

`ai-context` は現在の確定本文、診断一覧、カーソル、停止状態、カメラ、左右の姿勢と速度、フレーム設定を Markdown として出力します。末尾の TOML ブロックは `restore` で使える内容です。復元用 TOML だけを取得するには `dump [FILE]` を使います。ドラッグ中は先に編集を確定するか取り消します。

| コマンド | 入力と動作 |
| --- | --- |
| `paste-source [BASE_REVISION] JSON_STRING` | `.scriptsaber` 本文を一回の編集として置換する。プレーンテキストと Markdown のバッククォートで囲んだコードブロックに対応する。版の省略時は現在の確定版を使う |
| `paste-commands JSON_STRING` | 改行で区切った論理コマンドを先頭から実行する。空行を飛ばし、成功時は `commands` に元の行番号、コマンド名、応答を順に返す |

どちらも改行や引用符を JSON でエスケープして、一行のコマンドにします。`paste-source` が複数のコードブロックを見つけた場合は、`scriptsaber` または `.scriptsaber` とラベルの付いたブロックが一つだけあれば採用します。候補が複数ある場合や閉じていないフェンスがある場合は本文を保持してエラーを返します。貼り付けたソースに書きかけの式があっても、診断や補完を使いながら編集できます。

`paste-commands` は最初に失敗した行を 1 始まりで示し、そこで実行を止めます。先に成功した操作は適用済みです。同じ文書で確定した本文変更は一件にまとめ、通常の `undo` 一回で戻せます。バッチ内で明示的に実行する `undo`、`redo`、`example` はそこで履歴のまとまりを区切ります。本文を戻しても、カメラ・姿勢・速度・フレーム設定は保持します。`replace FILE`、`save`、`render FILE`、`dump FILE` などの CLI ファイル操作や入れ子の `paste-commands` はバッチの対象外です。

### PowerShell で AI の出力と一回の Undo を試す

前の Etched Saber の手順で作った `$studio`、`$work`、`$utf8` を使います。Windows PowerShell ではパイプで渡す本文と標準出力を UTF-8 として扱い、取得した AI 用のテキストを UTF-8 で保存します。

````powershell
$snapshot = Join-Path $work 'etched.toml'
$previousInputEncoding = $OutputEncoding
$previousOutputEncoding = [Console]::OutputEncoding
try {
    $OutputEncoding = $utf8
    [Console]::OutputEncoding = $utf8
    $context = 'ai-context' | & $studio restore $snapshot
    if ($LASTEXITCODE -ne 0) { throw 'AI context export failed' }
    [IO.File]::WriteAllLines((Join-Path $work 'ai-context.md'), [string[]]$context, $utf8)

    $original = 'show' | & $studio restore $snapshot
    if ($LASTEXITCODE -ne 0) { throw 'Could not read the original source' }
    $answer = @'
```scriptsaber
saber 0.0
// 緑の直方体に変更
blade {
    box { size = (52mm, 32mm, 700mm) }
    material { color = #40C080 }
}
```
'@
    $paste = 'paste-source 1 ' + (ConvertTo-Json -InputObject $answer -Compress)
    $reply = @($paste, 'check', 'undo 2', 'show') | & $studio restore $snapshot
    if ($LASTEXITCODE -ne 0) { throw 'Source paste or undo failed' }
    ($reply[1] | ConvertFrom-Json).meshes
    $afterUndo = $reply | Select-Object -Skip 3
    if (($afterUndo -join "`n") -cne ($original -join "`n")) {
        throw 'Undo did not restore the source'
    }
} finally {
    $OutputEncoding = $previousInputEncoding
    [Console]::OutputEncoding = $previousOutputEncoding
}
````

`ai-context.md` をチャットに貼り付けて相談できます。ここでは回答例のコードブロックを貼り付けると、`check` が `blade.blade` を返し、一回の Undo で Etched Saber の本文に戻ります。

複数の論理コマンドを渡す場合も、PowerShell で JSON 文字列に変換します。

```powershell
$commands = "speed left 4`nframe on`nspeed left"
$batch = 'paste-commands ' + (ConvertTo-Json -InputObject $commands -Compress)
$batch | & $studio restore (Join-Path $work 'etched.toml')
```

## Etched Saber で書きかけの式を試す

リポジトリのルートの PowerShell で、LF・BOM なしにそろえた作例を専用の作業フォルダーへコピーします。配布された exe を使う場合は、1 行目の実行ファイルのパスを指定し直してください。以下のバイト範囲はこの作例のための値です。別の本文では、その本文の版とバイト範囲を使います。

```powershell
$studio = (Resolve-Path '.\target\x86_64-pc-windows-msvc\release\scriptsaber-studio.exe').Path
$etched = [IO.File]::ReadAllText((Resolve-Path examples\design\etched-saber.scriptsaber).Path)
$work = Join-Path (Get-Location).Path ('target\studio-draft-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $work | Out-Null
[IO.File]::WriteAllText((Join-Path $work 'etched.scriptsaber'), $etched.Replace("`r`n", "`n"), [Text.UTF8Encoding]::new($false))
Push-Location $work
& $studio open etched.scriptsaber
```

開いた直後のセッションで以下を入力します。停止 8 を選び、`body` の式をまず `section.`、次いで `.material(` までの書きかけに変えます。二回目の置換ではコメント中に偽の宣言を加え、実際の `rib` に独立した単位の誤りを入れます。

```text
step 8
replace-text 1 [{"start":1129,"end":1190,"text":"section."}]
cursor 33 24
complete
status
render section-draft.png
replace-text 2 [{"start":1129,"end":1137,"text":"section.extrude(700mm, endScale = 0.15).material("},{"start":1226,"end":1258,"text":"// let example = box(0s, 0s, 0s) }\n    let rib = cylinder(1.5s, 680mm)"}]
complete 1178
diagnostics
status
render material-draft.png
replace-text 3 [{"start":1129,"end":1178,"text":"section.extrude(700mm, endScale = 0.15).material(etchedSteel)"},{"start":1267,"end":1337,"text":"let rib = cylinder(1.5mm, 680mm)"}]
status
check
quit
```

最初の補完では `extrude` が出て、PNG は停止 6 の閉じた断面を表示します。二回目は `etchedSteel` と `wrappedGrip` が候補に出て、`diagnostics` は未完の材質呼び出しと `1.5s` の誤りを報告します。`declarations` には `rib` が入り、`example` はコメントとして読み飛ばされます。二枚目の PNG は停止 7 の押し出し直後です。いずれもそのときの編集中の版の結果です。式を修正すると停止 8 に復帰し、`check` は刃と柄の 4 部品を返します。終了後は PowerShell で `Pop-Location` を実行してリポジトリのルートに戻ります。

## 復元して保存する

共有された TOML は UTF-8 でファイルに保存して復元します。`restore` は TOML に含まれる本文からセッションを作るので、作成元のファイルは不要です。復元後は確定本文に新しい版番号 1 が付き、Undo・Redo 履歴は空から始まります。表示や停止要求が別の本文に属する場合も、復元後の番号は直近の応答で確認します。`--source` に指定した既存ファイルまたは新規ファイルが `save` の書き込み先になり、`save` が成功した時点で保存済み本文が更新されます。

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

状態の内容に応じて `dump` が形式を選びます。`restore` は v1、v2、v3、v4 に対応しています。カメラ・姿勢・速度・フレームがすべて既定値なら v1〜v3 のいずれかになります。

| 版 | 書き出す状態 |
| --- | --- |
| v1 | 現在の本文を表示し、停止要求が通常の 0 |
| v2 | 現在の本文全体を評価でき、停止位置が 1 以上。`[execution].stop` を記録 |
| v3 | 旧版を表示中、現在版を部分評価して正の停止位置を表示中、または停止 0 に戻った理由を保持している |
| v4 | カメラ、左右の姿勢・速度、フレームのいずれかが既定値と異なる。v3 と同じ `[execution]` に加え、`[view]`、`[view.camera]`、`[view.left]` と `[view.right]` を記録 |

v3 と v4 の `[execution]` には表示中の本文の参照 `displayed_source` と `displayed_stop` が入ります。操作への停止要求があれば、`[execution.requested]` の `source`、`stop`、`operation`、`target` が要求の由来を記録します。`name_range` と `call_range` は、その操作の名前と呼び出しを `current` 上に対応付けた半開バイト範囲を TOML の 2 要素配列 `[start, end]` として保持します。名前の範囲は呼び出しの範囲に含まれます。停止 0 に戻った理由を保持する場合は `reset_reason` に `missing-operation` または `ambiguous-operation` が入ります。復元時は本文ごとに対応する停止を評価し直します。

v4 の `[view]` は `frame_enabled`、`[view.camera]` は `target_m`、`yaw_deg`、`pitch_deg`、`roll_deg`、`distance_m` を記録します。`[view.left]` と `[view.right]` の項目は `visible`、`position_m`、`rotation_deg`、`speed_mps` です。復元時もコマンドと同じ単位・値域が適用されます。

### 旧版の表示を別のセッションへ渡す

PowerShell で先ほどの作業フォルダーへ移動し、作例を開き直します。

```powershell
Push-Location $work
& $studio open etched.scriptsaber
```

新規セッションに以下を入力します。制御点の X を −12 mm に変更してから、最初の形状操作の箱幅を 0 mm にします。

```text
step 4
replace-text 1 [{"start":1013,"end":1016,"text":"-12"}]
render before-error.png
replace-text 2 [{"start":912,"end":916,"text":"0mm"}]
status
controls
render older.png
dump older.toml
step
render older-next.png
quit
```

この状態では `saved` が元の本文、`current` が箱幅 0 mm の本文、表示中の本文が箱幅 40 mm で制御点だけ変更した版です。停止 4 の `older.png` は `before-error.png` と一致します。`controls` の `readOnly` は `true` で、評価が止まった箇所は現在版の `evaluationStopped` に出ます。最後の `step` は旧版の停止 5 に進みます。

PowerShell で `& $studio restore older.toml` を実行し、以下を入力します。元の `.scriptsaber` が別の環境に引き継がれていなくても、TOML だけで同じ表示と次の停止を再現できます。

```text
status
render restored.png
step
render restored-next.png
replace-text 1 [{"start":912,"end":915,"text":"40mm"}]
status
check
quit
```

`restored.png` は `older.png`、`restored-next.png` は `older-next.png` と一致します。箱幅を修正すると、旧版で進んだ停止 5 から元の停止要求 4 に戻り、修正した現在版を表示します。PowerShell では `Get-FileHash` で PNG の一致を確認でき、`Pop-Location` でリポジトリのルートに戻れます。

## テスト

次のワークスペースコマンドで CLI と Engine の両方を検証できます。

```powershell
cargo test --locked --manifest-path tools/Studio/Cargo.toml --target-dir target
cargo fmt --all --manifest-path tools/Studio/Cargo.toml -- --check
cargo clippy --locked --manifest-path tools/Studio/Cargo.toml --all-targets -- -D warnings
cargo doc --locked --manifest-path tools/Studio/Cargo.toml --no-deps
```
