# ScriptSaber デスクトップ

`ScriptSaber.exe` は同じフォルダーの `scriptsaber.dll` を読み込み、DLL が返す画面と 3D プレビューを Direct3D 11 で描画します。通常のウィンドウ、起動中のウィンドウへのライブ操作、ウィンドウを作らないバッチ描画で、同じ C ABI と描画経路を使います。[統合ランタイム C ABI](../../docs/spec/abi.md)

## ビルドと起動

Windows 10 以降、Direct3D 11 機能レベル 11.0 の GPU、Visual Studio の C++ x64 ビルドツール、Windows SDK、Rust の `x86_64-pc-windows-msvc` ターゲットを使用します。[Rust の準備](../../docs/guides/commands.md#rust-ワークスペース) を済ませてリポジトリのルートでビルドすると `target/desktop/` に exe と DLL がそろいます。[配布用 ZIP](../../docs/guides/commands.md#配布ファイルを作る) には `ScriptSaber.exe`、`scriptsaber.dll`、`LICENSE`、`OFL-1.1.txt` を直下に収めます。4ファイルを同じフォルダーに展開します。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File hosts/desktop/Build.ps1
$exe = (Resolve-Path target/desktop/ScriptSaber.exe).Path
Start-Process -FilePath $exe
```

画面は論理 960×600 以上を想定し、1280×720 以上を推奨します。左に 3D プレビューとスイング操作、右に **Sabers（作品一覧）**、**Adjustments（調整）**、**Events（イベント）**、**Source（ソース）**、**AI** の 5 タブを表示します。

プレビューの背景は全表示モードで暗い灰色です。セイバーの 3D 表示では 10 cm 間隔のグリッドと、根元（0）・刃方向 1 m の強調線を寸法の目安にできます。グリッドの 0〜1 m と作品全体が枠内に収まるように自動で調整します。

内蔵作例 **Astral Hilt** ではスイングで星屑が増え、ノーツカットの試射でまとまって光ります。

左上の **File（ファイル）** メニューからフォルダー選択、表示言語の切替、**Reset（初期値）** ができます。選んだフォルダー直下の `.scriptsaber` が内蔵作例と並びます。調整は `adjusted/<親 Content ID>.scriptsaber` に自動保存され、次回の起動や一覧の読込時に復元されます。**初期値** を押すと派生ファイルを削除して作者の作品に戻り、イベントをすべて有効にして長軸回転を初期化します。選択作品、言語、イベントの有効設定、最後に再生したスイングの BPM は `runtime-state.json` に自動保存されます。ゲームと同じフォルダーを選んでいる場合は、保存時にゲームの Mod 有効状態も保持します。

起動時にフォルダーを選ぶ場合は `gui --folder "D:\Sabers"` を指定します。Beat Saber のインストール先は `gui --beat-saber "D:\Games\Beat Saber"` で指定でき、配下の `UserData/ScriptSaber/` を開きます。そこにフォルダーがなければ作成します。exe をゲーム直下か `Libs/Native/` に配置した場合はゲーム側のフォルダーを自動で探します。単体動作時の既定の作業フォルダーは `%LOCALAPPDATA%/ScriptSaber/` です。Beat Saber のフォルダーを指定した場合は、ゲーム内のビューワーと `runtime-state.json` を共有します。

3D プレビューは切っ先が上を向く視点から始まります。枠内の横ドラッグで長軸回転、縦ドラッグで見下ろす角度の調整、ホイールの上・下で拡大・縮小ができます。**Reset view（視点リセット）** は初期視点に戻します。AI の `capture` が設定した視点とフォーカスも、撮影後に画面から操作できます。

調整タブではスライダー左端の **←** で、その項目だけを初期値に戻せます。共通調整の倍率は 100%、作者パラメーターは作者が宣言した既定値に戻ります。軌跡を作品の色に戻すには **軌跡の色** をオフにします。

## ソースを編集する

作品を選び、右側の **Source（ソース）** を開きます。上部の欄で保存ファイル名を変更できます。タブや作品を切り替えても、編集内容はセッション内のドラフトに残ります。**Save（保存）** で作品を保存し、**Revert（戻す）** で保存済みの本文に戻します。長い本文行はエディターの幅で折り返します。本文はマウスのドラッグ、Shift＋方向キー、Ctrl+A で選択できます。診断をクリックすると該当行に移動します。Ctrl+Z と Ctrl+Y で編集を取り消し、やり直せます。

カーソル位置に補完候補があれば自動で表示します。文字入力で候補が出ると 1 番目が選ばれ、上下キーで候補を移動し、Enter または Tab で確定できます。カーソル移動、候補の確定、貼り付け、取り消し・やり直しの直後は、候補をクリックするか、Ctrl+Space でキーボード選択を始めて確定します。キーボード選択中に Esc を押すと、一覧を残したまま本文の操作に戻ります。もう一度 Esc を押すと一覧を閉じます。

本文の下に、補完候補の選択状態に応じたショートカットを表示します。IME 変換中は Esc で変換を取り消す案内に切り替わります。画面幅が狭いときは、収まる項目を先頭から 1 行に表示します。

**ソース** を表示しているときは、左プレビュー枠内の左上に **3D preview（3D 表示）**・**断面（XY または RZ）**・**Texture（テクスチャ）**・**Material（材質）** が並び、現在のモードが強調されます。**Step execution（ステップ実行）** の `<<`・`<`・`>`・`>>` で、先頭・前・次・末尾の位置へ移動します。移動先がテクスチャを作る操作ならテクスチャ、材質そのものを生成・更新する操作なら材質球、輪郭の操作なら断面（旋盤用は RZ、その他は XY）が表示されます。メッシュに材質を適用したときは 3D 表示になります。操作のソース行番号を含むステップ位置の表示を押すと、対応する操作の行へスクロールします。`path2` の白い制御点は両軸、黄の制御点は数値リテラルで書かれた軸をドラッグで編集できます。

テクスチャ画面では、選択中のテクスチャ操作の結果を表示します。縞は UV、色・法線ノイズはローカルの XZ 断面を表示し、法線ノイズは球の陰影も確認できます。画像にポインターを重ねると、見出しの下にセルの座標と RGB が表示されます。[表示の規則](../../docs/spec/rendering-contract.md#35-studio-のテクスチャ材質表示)

**Isolate（対象のみ）** をオンにすると、3D 表示で選択中のステップが対象とする部品だけを拡大して表示します。対象は選択中の手で、両手表示では右手です。一致する部品のないステップでは通常の表示に戻ります。材質画面では選択中の材質を半径 50 mm の球で表示し、主な材質値をモード名と同じ帯に表示します。

左プレビューの **Play（再生）** を押すと、停止中に表示している BPM で直立から再生します。初回は 15 BPM で、次回起動時は保存した BPM を表示します。**Faster（速く）** は停止中なら 15 BPM で再生し、再生中なら倍速にします。**Slower（遅く）** は再生中のテンポを 15 BPM を下限として半分にし、15 BPM で押すと停止して軌跡が消えます。

**Events（イベント）** には選択中のセイバーが参照する組み込みイベントが並びます。表示された種類の有効設定を切り替え、各行の試射ボタンでプレビューを確認できます。`events.combo` を参照する作品では、同じタブで試射用コンボを増減し、`0` で戻せます。組み込みイベントとコンボのどちらも参照しない作品には「このセイバーにはイベントの演出がありません」と表示します。

## AI とセッション TOML

AI タブの **Chat AI** で **Copy AI guide** を押し、ガイドをチャットの最初に貼ります。返された `scriptsaber-ai` コードブロックをコピーし、**Paste & Run** で実行すると、結果がクリップボードに入ります。`capture` の結果はプレビュー領域の画像です。Windows のクリップボードに PNG と 32 ビット DIB の両形式を登録します。

**Agent AI** では実行中のウィンドウに接続するコマンドを含むプロンプトをコピーできます。エージェントは `ScriptSaber.exe ai-guide [--pipe NAME]` で DSL とコマンドのガイドを取得し、`live ai` で作業中の作品を操作します。ガイドの取得はウィンドウや作品フォルダーを必要としません。カスタムパイプを使う場合は `live --pipe NAME ai` を指定します。最後に実行した AI コマンドは Agent AI の履歴に表示されます。

**File（ファイル）** → **Export session TOML** でデバッグ用のセッションをクリップボードにコピーします。TOML をクリップボードに入れ、**Import session TOML** を押すと、ドラフトとプレビューの停止位置などを復元します。


## バッチ描画

検証スクリプトは派生の保存・再読込・初期化、ソースコマンド、AI ガイドとコマンド、プレビュー PNG の寸法を確認し、960×600 と 1280×720 の英語・日本語で 5 タブとファイルメニューを GPU から撮影します。PNG とコマンド結果は `target/desktop/runs/<runId>/` に出力します。バッチだけを実行する場合は `-BatchOnly` を付けます。

Windows の通常ウィンドウでの手操作と、OS が表示する IME 候補ウィンドウは自動検証の範囲外です。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File hosts/desktop/Test.ps1
```

コマンド間を `--then` でつなぐと、1 セッション内で左から順に実行します。途中で失敗すると、それまでの結果とエラーを返します。完了済みの保存は元に戻りません。`live` の要求は 4 MiB までで、応答は必要に応じて分割して転送し、1 件の JSON として返します。次の例は作例を一時フォルダーに保存し、PNG と JSON を `target/desktop/` に書き出します。

```powershell
$exe = (Resolve-Path target/desktop/ScriptSaber.exe).Path
New-Item -ItemType Directory -Force target/desktop/fixture | Out-Null
$args = 'batch --folder target/desktop/fixture --size 960 600 --json target/desktop/batch.json ' +
    'save sample.scriptsaber examples/astral-hilt.scriptsaber --then select sample.scriptsaber ' +
    '--then capture target/desktop/preview.png --then click 0.865 0.06 --then capture target/desktop/source.png'
$process = Start-Process -FilePath $exe -ArgumentList $args -WindowStyle Hidden -Wait -PassThru
if ($process.ExitCode -ne 0) { throw (Get-Content target/desktop/batch.json -Raw -Encoding UTF8) }
```

`--size` は物理画素です。画面は論理寸法に合わせて組み替わります。高 DPI の描画は `--dpi 1.5` などで指定できます。`capture` は GPU で描いた同じ画面を読み戻して PNG にします。`--json` を付けるとコマンドごとの結果と状態を UTF-8 で保存します。標準出力が使える場合にも同じ JSON を返します。失敗したコマンドで実行を止め、終了コード `1` と `ok: false` を返します。それまでに完了した保存などの操作は残ります。

`live` と `batch` で `--json FILE` への保存に失敗した場合は、コマンド実行で得た `ok`、`results`、`error` を保持し、`jsonError` を追加した JSON を標準出力に返します。この場合、コマンド列が成功して `ok: true` でも、終了コードは `1` です。

## ライブ操作

`live` は同じユーザーの起動済みウィンドウへ、ローカルの名前付きパイプでコマンドを送ります。既定のパイプ名は `desktop` です。複数のウィンドウを使う場合は、起動時と `live` の両方に同じ `--pipe NAME` を指定します。以下は検証用に非表示で起動し、検証用インスタンスだけを終了する例です。日常操作では起動時の `--hidden` を外します。

```powershell
$exe = (Resolve-Path target/desktop/ScriptSaber.exe).Path
$pipe = 'verify-' + [guid]::NewGuid().ToString('N')
New-Item -ItemType Directory -Force target/desktop/fixture | Out-Null
$server = Start-Process -FilePath $exe -ArgumentList "gui --hidden --pipe $pipe --folder target/desktop/fixture" `
    -WindowStyle Hidden -PassThru
try {
    $command = "live --pipe $pipe --json target/desktop/live.json " +
        'save example.scriptsaber examples/astral-hilt.scriptsaber --then list ' +
        '--then select example.scriptsaber --then capture target/desktop/live.png'
    $process = Start-Process -FilePath $exe -ArgumentList $command -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw (Get-Content target/desktop/live.json -Raw -Encoding UTF8) }
} finally {
    if (!$server.HasExited) {
        Start-Process -FilePath $exe -ArgumentList "live --pipe $pipe quit" -WindowStyle Hidden -Wait
    }
}
```

| コマンド | 操作 |
| --- | --- |
| `folder DIR` / `beat-saber DIR` | 参照先を切り替え、作品一覧と設定を読み込む。 |
| `list` / `select ID` | 内蔵と外部の一覧、派生ファイルを読み直す。`select` は `list` に含まれる `id` の作品を選ぶ。 |
| `notify EVENT SECONDS HAND_OR_COMBO` | 曲内時刻の通知を送る。`combo` はコンボ数、`full-combo` は `song`、`note-cut`・`wrong-direction`・`wrong-hand`・`bomb-cut` は `left` または `right` を指定する。 |
| `frame SECONDS SPEED` / `reset-song` | ビューワーのメッシュ色を、指定した曲内秒と速度 m/s で診断する。`reset-song` は履歴と診断サンプルを初期化する。 |
| `save ID INPUT_FILE` | UTF-8 の本文ファイルを選択中フォルダー直下の `.scriptsaber` に保存する。新規・上書きに対応する。 |
| `preview-colors LEFT RIGHT` | プレビューの左右のプレイヤー色をそれぞれ `RRGGBB` で指定する。 |
| `studio open FILE` | UTF-8 の本文をソースタブで開き、末尾ステップを表示する。結果は診断件数 `diagnostics`、ステップ数 `steps`、選択位置 `stop`。 |
| `studio diagnostics` | 現在の診断を配列で返す。行と列は 1 始まり、範囲は UTF-8 の半開バイト範囲。 |
| `studio steps` / `studio step N\|last` | ステップ一覧 `steps` と選択位置 `stop` を取得するか、ステップを選択する。番号は先頭の操作前が 0、最初の操作が 1。選択時は操作に応じて表示モードを切り替える。 |
| `studio save` / `studio revert` | ソースタブの本文を保存するか、保存済みの本文に戻す。 |
| `ai get [--fields CSV]` / `ai diagnostics` | 本文とプレビューの状態を取得する。操作一覧と由来は `--fields steps,stepSource` で取得する。`displayedRevision` は操作の版、`currentRevision` は本文の版。`stale` が真のときは旧表示の行を現本文に適用しない。診断だけを確認するときは `ai diagnostics` を使う。 |
| `ai write --file FILE` / `ai write --stdin` | UTF-8 の本文全体をドラフトに適用する。既存の未保存編集を置き換えた場合は `overwroteUnsavedDraft` を返す。 |
| `ai new [NAME]` / `ai save [NAME]` | 1 m のスターターを開くか、作業中のソースを保存する。保存に名前を付けると別名保存になり、CLI はディスクへの書き込み完了後に結果を返す。 |
| `ai complete LINE COL` / `ai step N\|last\|PART` | 1 始まりの行番号と文字位置で補完を取得するか、ステップを選択する。対象名を指定すると、完全一致する最後の操作を選ぶ。 |
| `ai bounds [all\|blade\|grip\|PART]` | 評価停止時はエラーを返し、`get` の最終メッシュは空、頂点数は 0 とする。完走時は右手メッシュの境界とサイズを、全体とパーツごとに mm 単位で返す。 |
| `ai rotate DEG` / `ai swing stop\|play [BPM] [advance SECONDS]` | 長軸角度を設定するか、スイングと試射時計を操作する。 |
| `ai event EVENT [left\|right]` / `ai combo N` | 組み込みイベントを試射するか、試射用のコンボ数を指定する。 |
| `ai capture [OPTIONS] --out OUTPUT.png` | プレビュー領域を PNG に保存する。`--out` の位置は撮影オプションの前後どちらでもよい。結果に絶対パス `output` と物理画素寸法 `width`・`height` が入る。 |
| `click X Y` / `move X Y` / `press X Y` / `release X Y` | 左上 `(0,0)`、右下 `(1,1)` のウィンドウ座標でポインター入力を送る。 |
| `scroll X Y DELTA` | 指定位置で論理画素単位のスクロールを送る。正の値が下方向。 |
| `key KEY` / `text TEXT` / `text-file FILE` / `preedit TEXT` / `focus-lost` | キー操作、確定文字列、UTF-8 ファイルの本文、IME の未確定文字列、フォーカス喪失を送る。Studio では `select-all`、`select-left` などの選択、`undo`、`redo`、`complete` も使える。 |
| `advance SECONDS` | 指定秒数を経過時間としてビューワーまたは Studio の再生へ渡す。 |
| `state` / `status` | 最後に保存した設定と、現在の描画・入力状態をそれぞれ調べる。 |
| `capture OUTPUT.png` | 現在の画面を GPU から読み戻す。 |
| `quit` | ライブ操作の対象ウィンドウを閉じる。 |

`status.previewTime` は表示側の試射時計、`status.diagnosticTime` は `frame` と曲内時刻から決まる診断用の時計です。`frame` と `reset-song` は Studio の試射時計を動かしません。

`status` には UI・アトラス・プレビューの更新番号、入力フォーカス、現在の設定、直近の I/O 要求の結果が入ります。`batch` と `live` では、座標を使わずにソースタブを操作できます。

`ai capture` は既定で最終ステップを直立停止の 3D で撮影します。`step N|last|PART` では選んだ操作の表示を使います。対象名を指定すると最後の形状操作を優先し、`step PART mode material` では最後の材質操作を選びます。`focus` を指定したときは 3D が既定になり、`mode 3d|section|texture|material` で表示を明示できます。`highlight` を付けると選択箇所を着色し、`swing BPM SECONDS` は直立姿勢から指定秒数だけ進めます。

`size 1024` は 1024×1024、`size 1280x720` は 1280×720 ピクセルで、ウィンドウの寸法や DPI とは独立してプレビューを撮影します。各辺には 256～2048 の整数を指定できます。CLI 応答の `captureSize` に指定寸法が入り、Chat AI でも同じ解像度を指定できます。

`focus all|blade|grip|PART`、`zoom 0.25..16`、`pitch -90..90` で 3D の構図を変えられます。`view front|side|top|bottom|iso` は定型の構図です。`top` は刃先側、`bottom` は柄の底側から見ます。`angle DEG` と `pitch DEG` を明示すると、定型の対応する角度を上書きします。`focus` は選択中の手（両手表示では右手）を基準にします。たとえば `ai capture hand right view top focus blade zoom 2 --out blade.png` で、右手の刃を刃先側から撮影します。

`focus z=-200mm` はセイバーの Z 座標で前後 60 mm を構図に収めます。`focus z=-250mm..-150mm` では範囲を直接指定できます。`isolate` を付けた 3D 撮影では、`focus` に一致するメッシュか、`focus all` の場合は `step` の対象メッシュだけを描画します。

```powershell
$process = Start-Process -FilePath target/desktop/ScriptSaber.exe -ArgumentList (
    'batch --json target/desktop/studio.json studio open examples/pulse-reactor.scriptsaber ' +
    '--then studio diagnostics --then studio steps --then studio step last ' +
    '--then capture target/desktop/studio.png --then status'
) -WindowStyle Hidden -Wait -PassThru
```

ソースと AI コマンドの応答は各コマンドの `result` に入ります。`status.viewer.source` で本文・診断件数・表示ステップ・表示モードを確認できます。`studio open` で読み込んだ本文の保存名には `saber-edit.scriptsaber` をもとにした空き名が入ります。`batch` も同じ AI コマンドを扱います。
