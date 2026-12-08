# ScriptSaber デスクトップ

`ScriptSaber.exe` は同じフォルダーの `scriptsaber.dll` を読み込み、DLL が返す画面と 3D プレビューを Direct3D 11 で描画します。通常のウィンドウ、起動中のウィンドウへのライブ操作、ウィンドウを作らないバッチ描画で、同じ C ABI と描画経路を使います。[統合ランタイム C ABI](../../docs/unified-runtime-abi.md)

## ビルドと起動

Windows 10 以降、Direct3D 11 機能レベル 11.0 の GPU、Visual Studio の C++ x64 ビルドツール、Windows SDK、Rust の `x86_64-pc-windows-msvc` ターゲットを使用します。リポジトリのルートでビルドすると `target/desktop/` に exe と DLL がそろいます。配布時は両方を同じフォルダーに置きます。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File hosts/desktop/Build.ps1
$exe = (Resolve-Path target/desktop/ScriptSaber.exe).Path
Start-Process -FilePath $exe
```

**Open folder** でフォルダーを選ぶと、内蔵 5 作品と並んで直下の `.scriptsaber` が表示されます。左ペインの **Sabers（作品一覧）** で **All**・**Blade**・**Grip**・**Trail** を切り替え、作品を選びます。**Adjustments（調整）** ではスイングの BPM、共通調整、作者のパラメーターなどを確認・変更できます。**Faster（速く）** で 15 BPM から再生し、再生中は倍速にします。**Slower（遅く）** は 15 BPM を下限として半速にし、15 BPM で押すと直立に戻って軌跡が消えます。**Events（イベント）** ではゲーム用イベントの有効設定を変更できます。

右ペインは 3D プレビュー、ラベル欄、**Studio**・**Reset（初期値）**・**Save（保存）** です。縦長のウィンドウではプレビュー側を上に、タブ側を下に置きます。**Save** は使用中の作品、調整、イベント設定、ラベル、表示言語を `runtime-state.json` に保存し、結果をヘッダーに表示します。次回同じフォルダーを選ぶと設定を復元します。

起動時にフォルダーを選ぶ場合は `gui --folder "D:\Sabers"` を指定します。Beat Saber のインストール先は `gui --beat-saber "D:\Games\Beat Saber"` で指定でき、配下の `UserData/ScriptSaber/` を開きます。そこにフォルダーがなければ作成します。exe をゲーム直下か `Libs/Native/` に配置した場合はゲーム側のフォルダーを自動で探します。単体動作時の既定の作業フォルダーは `%LOCALAPPDATA%/ScriptSaber/` です。Beat Saber のフォルダーを指定した場合は、ゲーム内のビューワーと `runtime-state.json` を共有します。

切っ先が上を向く固定視点で、3D 表示の矩形に自動で収まります。矩形内から横にドラッグすると長軸の周りに回転し、矩形の幅で 1 回転します。作品の切り替えや画面の開き直しで角度が戻ります。ビューワーの **Reset** は調整値とイベント、長軸回転を初期化し、スイング速度とタブ選択を保ちます。スイングを停止しても角度は保たれます。

## Studio で作品を編集する

ビューワーで作品を選び、**Studio** を開きます。画面幅が狭いときや選曲タブでは **Source** と **Preview** をタブで切り替えます。長い本文行はエディターの幅で折り返します。本文はマウスのドラッグ、Shift＋方向キー、Ctrl+A で選択できます。診断をクリックすると該当行に移動します。Ctrl+Z と Ctrl+Y で編集を取り消し、やり直せます。

カーソル位置に補完候補があれば自動で表示します。文字入力で候補が出ると 1 番目が選ばれ、上下キーで候補を移動し、Enter または Tab で確定できます。カーソル移動、候補の確定、貼り付け、取り消し・やり直しの直後は、候補をクリックするか、Ctrl+Space でキーボード選択を始めて確定します。キーボード選択中に Esc を押すと、一覧を残したまま本文の操作に戻ります。もう一度 Esc を押すと一覧を閉じます。

本文の下に、補完候補の選択状態に応じたショートカットを表示します。IME 変換中は Esc で変換を取り消す案内に切り替わります。画面幅が狭いときは、収まる項目を先頭から 1 行に表示します。

右ペインの **Display（表示）** で **3D preview（3D 表示）**・**XY section（XY 断面）**・**Texture（テクスチャ）**・**Material（材質）** を切り替えます。**Step（ステップ）** の **First**・**Previous**・**Next**・**Last** を押すと、テクスチャを作る操作ではテクスチャ、材質を生成・適用・更新する操作では材質、`path2` の操作では XY 断面、ほかの位置では 3D が表示されます。基本図形のステップでは **XY section** に切り替えると、部品原点を通る断面を確認できます。ステップの見出しには操作のソース行番号が出ます。押すと対応する操作の行へスクロールします。`path2` の白い制御点は両軸、黄の制御点は数値リテラルで書かれた軸をドラッグで編集できます。

テクスチャ画面では、現在のテクスチャ操作の結果、本文のキャレット位置から参照されるテクスチャ、本文の最初のテクスチャの順で表示します。縞は UV、色・法線ノイズはローカルの XZ 断面を表示し、法線ノイズは球の陰影も確認できます。画像にポインターを重ねると、見出しの下にセルの座標と RGB が表示されます。[表示の規則](../../docs/studio-architecture.md#書きかけの解析と停止位置)

材質画面では、選択中のステップ、キャレット位置、本文の先頭の順で材質を選び、半径 50 mm の球と主な材質値を表示します。球を左右にドラッグして回転できます。

**Swing playback（スイング再生）** の **Slower（遅く）** と **Faster（速く）** はビューワーと同じ動作です。見出しの横に BPM または **Stopped（停止）** が表示されます。

**Trial events（試射）** の **Trial hand（試射する手）** で左手か右手を選び、**Note cut**・**Wrong direction（方向違い）**・**Wrong hand**・**Bomb** を試射します。**Combo +1**・**Full combo** も試せます。**Clear trial history（試射履歴を消去）** は通知履歴と現在コンボをリセットします。`.onFrame` の評価と試射時計はスイングの停止中も進み、速度と試射履歴に応じた色が反映されます。

Studio の最小ビューポートは横長 1280×720 px と縦長 390×844 px です。横長では左右分割でステップ操作を 4 列に並べます。縦長では本文・プレビュー・共有をタブで切り替え、ステップ操作と試射のイベントを 2 列に並べます。3D プレビューはどちらも高さ 200 px 以上で、幅は横長で 400 px 以上、縦長で 366 px です。

**Share** では AI への相談文をコピーし、回答を本文またはコマンドとして貼り付けます。セッション TOML は、本文、カーソル、ステップ、プレビュー設定と試射履歴を共有します。**Apply** は現在のセッションへ適用し、**Save & apply** は作品をフォルダーへ保存してからビューワーへ戻ります。内蔵作品から開くと保存名の初期値に `-edit` が付きます。保存名は **Share** で編集します。


## バッチ描画

コマンド間を `--then` でつなぐと、1 セッション内で左から順に実行します。下の例はリポジトリの作例を選び、PNG と JSON を `target/desktop/` に書き出します。

```powershell
$exe = (Resolve-Path target/desktop/ScriptSaber.exe).Path
$args = 'batch --folder examples --size 960 600 --json target/desktop/batch.json ' +
    'list --then select cone-and-rotate.scriptsaber --then capture target/desktop/preview.png ' +
    '--then press 0.61 0.37 --then move 0.70 0.37 --then release 0.70 0.37 ' +
    '--then capture target/desktop/preview-rotated.png --then click 0.556 0.935 --then capture target/desktop/studio.png'
$process = Start-Process -FilePath $exe -ArgumentList $args -WindowStyle Hidden -Wait -PassThru
if ($process.ExitCode -ne 0) { throw (Get-Content target/desktop/batch.json -Raw -Encoding UTF8) }
```

`--size` は物理画素です。画面は論理寸法に合わせて組み替わります。高 DPI の描画は `--dpi 1.5` などで指定できます。`capture` は GPU で描いた同じ画面を読み戻して PNG にします。`--json` を付けるとコマンドごとの結果と状態を UTF-8 で保存します。標準出力が使える場合にも同じ JSON を返します。失敗したコマンドで実行を止め、終了コード `1` と `ok: false` を返します。それまでに完了した保存などの操作は残ります。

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
        'save example.scriptsaber examples/cone-and-rotate.scriptsaber --then list ' +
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
| `list` / `select ID` | 内蔵と外部の一覧を読み直す。`select` は `list` に含まれる `id` の作品を全体に適用する。 |
| `part all\|blade\|grip\|trail ID` | 指定部品を選ぶ。`builtin/stock` を刃か柄に指定すると本体全体が標準になる。 |
| `notify EVENT SECONDS HAND_OR_COMBO` | 曲内時刻の通知を送る。`combo` はコンボ数、`full-combo` は `song`、`note-cut`・`wrong-direction`・`wrong-hand`・`bomb-cut` は `left` または `right` を指定する。 |
| `frame SECONDS SPEED` / `reset-song` | ビューワーのメッシュ色を、指定した曲内秒と速度 m/s で診断する。`reset-song` は履歴と診断サンプルを初期化する。 |
| `save ID INPUT_FILE` | UTF-8 の本文ファイルを選択中フォルダー直下の `.scriptsaber` に保存する。新規・上書きに対応する。 |
| `studio open FILE` | UTF-8 の本文で Studio を開き直し、末尾ステップを表示する。結果は診断件数 `diagnostics`、ステップ数 `steps`、選択位置 `stop`。 |
| `studio diagnostics` | 現在の診断を配列で返す。行と列は 1 始まり、範囲は UTF-8 の半開バイト範囲。 |
| `studio steps` / `studio step N\|last` | ステップ一覧 `steps` と選択位置 `stop` を取得するか、ステップを選択する。番号は先頭の操作前が 0、最初の操作が 1。選択時は操作に応じて表示モードを切り替える。 |
| `studio view 3d\|section\|texture\|material` | 3D・XY 断面・テクスチャ・材質の表示モードを切り替える。結果の `displayMode` はそれぞれ `preview`・`section`・`texture`・`material`。 |
| `click X Y` / `move X Y` / `press X Y` / `release X Y` | 左上 `(0,0)`、右下 `(1,1)` のウィンドウ座標でポインター入力を送る。 |
| `scroll X Y DELTA` | 指定位置で論理画素単位のスクロールを送る。正の値が下方向。 |
| `key KEY` / `text TEXT` / `text-file FILE` / `preedit TEXT` / `focus-lost` | キー操作、確定文字列、UTF-8 ファイルの本文、IME の未確定文字列、フォーカス喪失を送る。Studio では `select-all`、`select-left` などの選択、`undo`、`redo`、`complete` も使える。 |
| `advance SECONDS` | 指定秒数を経過時間としてビューワーまたは Studio の再生へ渡す。 |
| `state` / `status` | 最後に保存した設定と、現在の描画・入力状態をそれぞれ調べる。 |
| `capture OUTPUT.png` | 現在の画面を GPU から読み戻す。 |
| `quit` | ライブ操作の対象ウィンドウを閉じる。 |

960×600・DPI 1 の画面では `click 0.725 0.868 --then text 日本語 --then click 0.896 0.935 --then state --then status` でラベルを入力し、**Save（保存）** の結果と保存内容を確認できます。`status` には UI・アトラス・プレビューの更新番号、描画対象、入力フォーカス、現在のビューワー設定、直近の I/O 要求の結果が入ります。

960×600・DPI 1 の画面では、`click 0.232 0.140 --then click 0.208 0.210 --then advance 0.25 --then status` で 15 BPM の再生を確認できます。`click 0.081 0.210 --then status` で停止し、状態 JSON の `viewer.swingPlayback` が `null` に戻ります。

`batch` と `live` のどちらでも、座標を使わずに Studio を操作できます。

```powershell
$process = Start-Process -FilePath target/desktop/ScriptSaber.exe -ArgumentList (
    'batch --json target/desktop/studio.json studio open examples/etched-saber.scriptsaber ' +
    '--then studio diagnostics --then studio steps --then studio step last --then studio view 3d ' +
    '--then capture target/desktop/studio.png --then status'
) -WindowStyle Hidden -Wait -PassThru
```

Studio の操作結果は各コマンドの `result` に入ります。Studio が閉じているときに照会や切替をすると、応答の `ok` は `false` になります。開いている間は `status.viewer.studio` に本文・診断件数・表示ステップ・表示モードが入ります。入力ファイルは確認用の本文として読み込み、保存欄には `saber-edit.scriptsaber` をもとにした空き名を設定します。
