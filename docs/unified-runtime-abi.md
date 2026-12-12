# 統合ランタイム C ABI v1

[`crates/abi`](../crates/abi) が Windows DLL と WASM の共通 ABI v1 の型・数値・関数シグネチャを定義します。ビューワーは単一作品を選び、両手の 3D プレビューを表示します。既定の表示言語は英語です。デスクトップのライブ操作とバッチ操作も、画面入力と同じセッションを使います。

C ヘッダー、C# の明示レイアウトとネイティブ関数宣言、JS のオフセット・サイズ・定数は Rust の定義から生成します。ABI を変更するときは `crates/abi` を編集し、生成してから通常のテストで差分が消えたことを確認します。[ABI 宣言の生成と検査](commands.md#abi-宣言の生成と検査)

## 呼び出し順序とメモリ

1. `scriptsaber_create_v1` に `Vr=0`、`Desktop=1`、`Web=2`、`VrSolo=3` のいずれかを渡して、セッションハンドルを受け取ります。
2. `scriptsaber_set_viewport_v1` にペイン番号、論理幅・高さ、物理画素を論理画素で割った DPI 倍率を渡します。論理寸法は各 `1..=16384`、DPI 倍率は `0.25..=8` です。
3. 必要に応じて作品一覧と状態を登録します。入力を `scriptsaber_push_input_v1` でキューに積み、`scriptsaber_step_v1` に前回からの経過秒を渡します。最初の `step` で UI 描画データを生成します。
4. ペインごとの世代番号を使って描画データを更新し、`scriptsaber_poll_action_v1` で I/O 要求を取り出して処理します。処理結果を `scriptsaber_complete_io_v1` で返した後に `step` を実行します。
5. 終了時は `scriptsaber_destroy_v1` を呼びます。ハンドルは `uint32_t` で `0` は無効です。破棄済みハンドルの呼び出しは `InvalidState` です。

`Vr` は `Main=0`（展示）、`Left=1`（基本操作）、`Right=2`（作業タブ）の 3 ペインを使います。`Desktop`、`Web`、`VrSolo` は `Main` を使います。`VrSolo` の作業タブは `sabers`・`adjustments`・`events` です。存在しないペインの `scriptsaber_ui_mesh_v1` は `NotFound` を返します。

Windows は C の呼び出し規約 `cdecl` を使います。値はヘッダーのフィールド順に並び、個別にパックする必要はありません。長さと容量は `uint32_t` です。配列の容量は要素数、UTF-8 と R8 の容量はバイト数です。UTF-8 に終端 NUL は含めません。

呼び出し側がバッファを所有します。データ容量を `0`、データポインターを NULL、結果構造体を有効なポインターにして必要サイズを取得できます。`BufferTooSmall` では結果構造体に必要サイズが入り、どのデータ配列にも書き込みません。空の結果ではサイズ照会も `Ok` になります。同一セッションのサイズ照会とコピーの間に、対応する結果を更新する呼び出しを挟まないようホストで直列化します。領域が十分なアラインメント・長さ・有効期間を持ち、入力・データ出力・結果構造体の領域が重ならないことは呼び出し側が保証します。

WASM ホストは線形メモリに読み書きする領域を `scriptsaber_alloc_v1` で確保でき、返されたアドレスと同じサイズを `scriptsaber_free_v1` に渡して 1 回解放します。確保アドレスは 16 バイト境界です。サイズ `0` または確保失敗時は NULL が返ります。メモリ拡張後は JavaScript の `TypedArray` / `DataView` を更新します。

| ステータス | 意味 |
| --- | --- |
| `0` `Ok` | 成功 |
| `1` `BufferTooSmall` | 出力の容量不足 |
| `2` `InvalidSource` | 読み込んだ作品をコアで解釈できない |
| `3` `InvalidState` | 無効なハンドル、初回ステップ前の UI 取得、キュー満杯 |
| `4` `InvalidArgument` | 引数の構造、長さ、値が範囲外 |
| `5` `InternalError` | 本体内部の異常 |
| `6` `NotFound` | 対応する作品 ID、ページ、メッシュ、I/O 要求がない |

## I/O とコマンド操作

`scriptsaber_studio_command_v1(handle, command, command_length, source, source_length, json, capacity, count)` でソースと AI を操作できます。コマンドとペイロードは UTF-8 です。ソース操作は `open`、`diagnostics`、`steps`、`step N`、`step last`、`save`、`revert` です。`open` は `source` の本文でワークスペースを作成し、ソースタブを表示します。`save` は `SaveSource` を要求し、保存結果は I/O 応答で確定します。

応答は成功時に `{"ok":true,"result":…}`、本文が読み込まれていない場合などのコマンドエラー時に `{"ok":false,"error":"…"}` です。`count` は UTF-8 応答のバイト数です。`BufferTooSmall` ではソースワークスペースの状態を変えず、`count` をもとに同じコマンドを再度呼び出せます。成功後は `scriptsaber_step_v1` で描画データを更新します。

| コマンド | `result` |
| --- | --- |
| `open` | 診断件数 `diagnostics`、ステップ数 `steps`、選択位置 `stop`。 |
| `diagnostics` | `line`、`column`、`severity`、`message`、UTF-8 バイト範囲の `start`・`end` を含む配列。行と列は 1 始まり。 |
| `steps` | 選択位置 `stop` と、番号 `stop`、操作名 `operation`、対象 `target` などを持つ `steps` 配列。 |
| `step` | 選択後の `stop`。 |
| `ai-guide` | DSL リファレンスと CLI 操作を含む `guide`。 |
| `ai-host` | `{"exe":"…","pipe":"…"}` を `source` で受け取り、ガイドと Agent AI のプロンプトに使うホスト情報を設定する。 |
| `language en\|ja [nosave]` | 表示言語を `en` または `ja` に切り替える。`nosave` を省略すると `SaveState` も要求する（Web ホストのページ側言語切替と同期）。 |
| `ai get [--fields CSV]` | ファイル名、本文、診断、ステップ数、プレビューの状態。ステップ一覧は `--fields steps` で取得する。 |
| `ai diagnostics` | `file`、`dirty`、`diagnostics`。 |
| `ai bounds [TARGET]` | 最終ステップの右手メッシュの `minMm`、`maxMm`、`sizeMm` とパーツ別の `parts`。 |
| `ai new [NAME]` / `ai save [NAME]` | 新規ワークスペースを作成するか、`SaveSource` を要求する。どちらも `file` を返す。 |
| `ai write` | `source` の全文を編集として適用し、診断とステップの状態を返す。未保存の編集を置き換える場合は `overwroteUnsavedDraft` が入る。 |
| `ai complete` / `ai step` / `ai rotate` / `ai swing` / `ai event` / `ai combo` | 補完候補とシグネチャ、またはプレビュー操作の結果。 |
| `ai capture` | `capturePreviewRect: [left,top,right,bottom]` と表示状態。ホストは再描画後にこの矩形を使って PNG を保存する。 |

`source_length` は `open`、`ai-host`、`ai write` で指定し、その他の操作では 0 にします。上限は 65,536 バイトです。Desktop の `ScriptSaber.exe ai-guide` は `ai-guide`、`live ai` と `batch ai` は `ai <コマンド>` に対応します。Chat AI は同じコマンドを画面から実行し、テキスト結果には `WriteClipboard`、撮影には `CapturePreview` を要求します。

`scriptsaber_sync_catalog_v1` に UTF-8 JSON 配列 `[{"id":"saber.scriptsaber","name":"日本語の剣"}]` を渡します。`id` はホストが割り当てる一意の識別子で、最大 4096 バイトです。`name` は一覧表示で使用し、最大 512 バイトの 1 行に整えます。内蔵作例が一覧の先頭に並び、その後に外部作品が登録順で続きます。内蔵カタログの先頭を既定で選択します。`builtin/` で始まる ID は本体が管理します。外部作品は最大 4096 件、入力 JSON は最大 2 MiB です。

外部作品の本文を `scriptsaber_register_catalog_source_v1` に渡すと、`meta` の `title` と `author`、Content ID を一覧に反映します。本文が無効な場合は `InvalidSource` が返り、ファイル名で行を表示します。`scriptsaber_catalog_list_v1` は `id`、`name`、`title`、`author`、`contentId`、`builtin` の配列を UTF-8 JSON で返します。タイトルが空なら表示には `name` を使います。作品 ID を `scriptsaber_select_source_v1` で指定すると、その 1 本を選択します。

外部作品を選ぶと `ReadSource` がキューに積まれます。成功した読み込みには `.scriptsaber` の本文バイト列を返します。コアで読み込めない場合は `InvalidSource` が返り、作品一覧の選択と診断を保持します。選択が移った作品の読み込み結果は適用対象から外れます。選択中の作品に対する本文登録でも、定義を更新します。

`scriptsaber_save_source_v1` に外部 ID と UTF-8 本文（最大 65536 バイト）を渡すと `SaveSource` が積まれ、要求 ID を返します。ホストは結果を返した後、必要に応じて `sync_catalog` と `select_source` で新規・更新ファイルを画面へ反映します。保存先はホストが管理するフォルダーから解決します。本体は ID をファイルパスへ変換しません。部分的な編集中の本文も保存できます。

`scriptsaber_load_state_v1` は `SaveState` の UTF-8 JSON を受け取ります。省略フィールドには既定値を適用し、未知のフィールドがあると `InvalidArgument` を返します。`enabled`・`language`・`selected`・`events`・`swing_bpm` を変更すると `SaveState` を自動で要求します。`events` は成功カット、方向違い、手違い、ボム切断、フルコンボ成立の順です。`swing_bpm` は最後に再生した BPM で、既定値は 15 です。有限かつ 15 以上の数値を受け付けます。新規セッションは停止状態で始まり、再生操作で保存された BPM を使います。

```json
{
  "version": 1,
  "enabled": true,
  "language": "en",
  "selected": "saber.scriptsaber",
  "events": [true, true, true, true, true]
}
```

調整操作は元作品を保ったまま、`meta.adjustedFrom` と `adjust` を持つ派生本文を `SaveAdjusted` でホストへ渡します。Content ID は BOM を除き、改行を LF にそろえ、末尾に LF を一つだけ残した UTF-8 の SHA-256 を小文字 16 進 64 桁で表した値です。起動やカタログ更新時に、ホストは保存済みの派生本文と親 Content ID を `scriptsaber_register_adjusted_source_v1` に渡します。登録時には `meta.adjustedFrom` と親 Content ID の一致が必要です。対応する派生版があれば選択時に適用します。ファイルホストは `adjusted/<親 Content ID>.scriptsaber`、Web は IndexedDB の同名キーを使います。Reset は派生版を外して元作品に戻し、イベントをすべて有効にして長軸回転を初期化します。

`scriptsaber_viewer_state_v1` は `settings`、適用中の `contentId`、派生版を適用中かを示す `adjusted`、`page`、リストの `scroll`（論理画素）、`status` と `swingPlayback` を返します。Desktop と Web の `page` は `sabers`・`adjustments`・`events`・`source`・`ai` のいずれかです。VR 専用画面は `source` まで、VR Solo は `events` までを使います。`swingPlayback` は停止時に `null`、再生中は `{"bpm":15.0,"phase":0.25}` のように BPM と周期内の位相（0 以上 1 未満）を返します。ソースワークスペースを読み込み済みなら、選択中のタブにかかわらず `source` にファイル名、`dirty`、本文、診断件数、表示ステップ、試射時刻 `previewTime` などが入ります。

| `ActionInfo.kind` | 要求のペイロード | 成功時に返すデータ |
| --- | --- | --- |
| `1` `ChooseFolder` | 空 | 空。PC Mod はゲームフォルダーの一覧を再取得し、デスクトップは選択したフォルダーを `sync_catalog` で登録する。 |
| `2` `ReadSource` | ID の UTF-8 | `.scriptsaber` の本文 |
| `3` `SaveState` | 設定 JSON | 空 |
| `4` `ReadClipboard` | 空 | UTF-8 テキスト |
| `5` `WriteClipboard` | UTF-8 テキスト | 空 |
| `6` `SaveSource` | `{"id":"…","source":"…"}` の UTF-8 JSON | 空 |
| `7` `SaveAdjusted` | `{"parentContentId":"…","source":"…"}` の UTF-8 JSON。本文が空なら派生ファイルを削除する。 | 空 |
| `8` `CapturePreview` | `{"rect":[left,top,right,bottom]}` の UTF-8 JSON。座標は論理ビューポート上の左上原点。 | 空または物理画素寸法を示す UTF-8 JSON `{"width":W,"height":H}` |

`CapturePreview` を受け取ったホストは最新のフレームを描画し、DPI を反映して矩形を切り出します。Desktop は PNG と `CF_DIB`、Web は `image/png` をクリップボードへ書き込みます。撮影や書き込みに失敗した場合、または VR で受け取った場合は `Failed` で完了します。クリップボードのテキストは UTF-8 換算で最大 2 MiB です。

`poll_action` は FIFO で `id`、`kind`、`byte_count` を返します。`Ok` の時点でキューから取り出し、同じ要求 ID を 1 回だけ完了できます。空のペイロードは容量 `0` の呼び出しで受領できます。キューが空なら `NotFound` です。完了コードは `Success=0`、`Canceled=1`、`Failed=2` です。失敗時は任意で UTF-8 の詳細を返せます。キューと取り出し済みの未完了要求を合わせた上限は 128 件です。

## 入力とフレーム更新

入力イベントの `pane` は対象ペインを指定し、`x,y` はそのペインの左上を `(0,0)`、右下を `(1,1)` とする正規化座標です。ドラッグ中に画面から出た場合も範囲外の位置を渡せます。スクロールの `value` は論理画素単位で、正方向が下です。ウィンドウがフォーカスを失った場合は `FocusLost` を送ります。

`SCRIPTSABER_INPUT_ROTATION_AXIS`（種別 `8`）は、VR で正面ペインか Solo タブのパネルを指している間、右スティックの横軸を各フレームの `step` の前に渡します。本体は `pane=Main` の横軸入力だけを適用します。`x,y` はパネル上の照準、`value` は左を負、右を正とする有限の軸値（`-1..1` に制限）、`code` とテキスト長は `0` です。各 `step` は最後の軸入力をその呼び出しの経過秒で積分します。照準がパネル外、軸入力がない、または入力後に `FocusLost` を受けた場合、角度は進みません。絶対値 0.2 以下はデッドゾーンで、0.2 から 1.0 までの倒し量に比例して最大 180°/秒で、ドラッグと同じ局所 +Z 周りの角度を更新します。

`SCRIPTSABER_INPUT_ZOOM_AXIS`（`InputKind::ZoomAxis = 9`）は同じ入力構造体で縦軸を渡します。`value` は上を正として拡大し、下を負として縮小します。VR の `Main` に 3D 模型が表示され、照準がペイン内にあるとき、デッドゾーン 0.2 を超えた最後の縦軸入力を経過秒に応じて適用します。倍率は `PreviewScene` の範囲に制限します。ファイルメニューが開いている間や、入力後の `FocusLost` ではズームを適用しません。

キー操作はヘッダーに定義した操作コードで送ります。文字入力と IME 確定は `Text` で、IME 変換中の文字列は `Preedit` で渡します。IME 状態を消すときは空の `Preedit` を送ります。この 2 種類だけ UTF-8 のペイロードを取り、上限は 65,536 バイトです。Studio の本文では `SelectLeft` などで選択範囲を伸ばし、Copy と Cut はその範囲、Paste は選択範囲またはカーソル位置に作用します。

`StepInfo.flags` のビット 0・2・3 はそれぞれ Main・Left・Right の UI メッシュの更新、ビット 1 はプレビューの更新を示します。56 バイトの構造体に含まれる `mesh_generations[3]` は Main・Left・Right の順で、未使用のペインは 0 です。`atlas_generation` はページへの字形追加、`scene_generation` は画面のプレビューの変更で進みます。`preview_content_generation` は `Preview` の形状・静的材質・トレイル定義・フレームプログラムが変わると進みます。スイング、視点や試射で時々刻々と変わる値には `scene_generation` を使います。`pending_actions` は未受領の要求数、`text_focused` は IME の入力先の有無、`atlas_pages` は利用可能なページ数です。前回の呼び出しからの実時間を有限かつ非負の秒数で渡します。ランタイムはスイングの位相とイベントタブの試射時計に経過分を反映してから、その呼び出しの入力を取り込みます。

`preview_handheld`（オフセット 40）は VR 専用画面が手持ちを要求するときに 1 になります。専用画面の新しいセッションは手持ちから始まります。`preview_time_s`（オフセット 48）は Viewer または Studio の現在の試射時計で、`Preview` のフレーム評価に渡します。姿勢を記録するトレイルの時刻にはホストのメニューの実時間を使います。

## 2D 描画

`scriptsaber_ui_mesh_v1` の第 2 引数に対象ペインを指定します。`ScriptSaberUiVertex` は 48 バイトで、アラインメントは 4 バイトです。インデックスは `uint32_t` で頂点配列全体を参照します。バッチは順番に描画し、各バッチの `index_offset .. index_offset + index_count` を使います。各バッチは四角形を 2 三角形ずつ（頂点順 `a,b,c,a,c,d`）格納します。四隅の色と種類は共通です。曲面ホストはこの単位で辺を分割し、位置と UV を補間します。座標は左上原点の論理画素で、三角形は画面上で時計回りです。各 `clip_rect` は `[left, top, right, bottom)` です。平面ホストは物理画素へ換算したシザー、曲面ホストは補間した論理座標によるクリップを使えます。色は下位バイトから R、G、B、A の RGBA8 で、sRGB・ストレートアルファです。

| `UiVertex.kind` | 描画 |
| --- | --- |
| `0` | 単色。`atlas_page` は `UINT32_MAX`。 |
| `1` | SDF。バッチの `atlas_page` で R8 テクスチャを選択し、左上原点の `uv` で線形補間する。 |
| `2` | テクスチャ用の予約値。 |
| `3` (`SCRIPTSABER_UI_PANEL`) | 塗りと内側の枠線を持つ角丸パネル。`atlas_page` は `UINT32_MAX`。 |

パネルの `uv` は中心原点でシアー適用前の論理座標です。シアーは `pos` に反映済みで、正の傾きは上端を右、下端を左へ移します。字形のシアーも `pos` に反映済みで、基準は字形のベースラインです。各ホストは位置と UV をそのまま補間します。`sdf_params` はパネルの半幅・半高、`corner_radius` と `border_width` は論理画素単位です。`border_color` は頂点色と同じ RGBA8 形式で、`reserved` は 0 です。ホストは符号付き距離の画面空間微分から角と枠線の画素被覆率を求めます。

`scriptsaber_ui_atlas_v1` は各ページの世代、1024×1024 の R8 行優先データを返します。画素は上の行から並び、行のパディングはありません。画面に必要になった字形を順次追加し、既存の UV はセッション中保持します。`atlas_generation` が変わったらページごとの世代を照会し、変更したページだけアップロードできます。R8 は線形の UNORM として読みます。

字形の内側ほど値が大きく、種類 `1` の `UiVertex.sdf_params` は `[距離の片側幅（テクセル）, エッジ閾値]` です。現在は `[5, 0.5]` です。サンプル値を `s`、閾値を `e` として `w = max(0.5 * fwidth(s), 1.0 / 255.0)` とし、`smoothstep(e - w, e + w, s)` を頂点色のアルファに乗算します。

既定の同梱 OTF は Noto Sans Mono CJK JP Regular です。ビルド時に差し替えられる同梱 TTF または OTF の字形・送り幅を `ttf-parser` で取得します。文字列を縦方向に中央揃えするときは、アセンダーと負のディセンダーの平均を em 単位に換算してベースラインを置きます。未収録の Unicode スカラー値には同フォントの U+FFFD を使います。既定フォントの著作権表示と利用条件は `crates/ui/assets/OFL-1.1.txt` にあります。

## アクティブセイバーとプレビュー

セイバーの中身を読む関数は、セッションハンドルの次に `content_kind` を取ります。`Active=0` はプレイ用の選択作品と曲内の履歴、`Preview=1` は最後の `step` 時点の画面と同じ中身と試射履歴です。Viewer の `Preview` は選択作品、Studio では表示ステップの形状・材質・トレイル定義です。材質モードでは右手の形状として材質の球を返します。

`scriptsaber_saber_v1` は `Left=0` または `Right=1` に対してメッシュ数、トレイル数、有効値 `enabled`、標準トレイルの表示指定 `stock_trail`、イベント有効マスクを返します。構造体は 24 バイトです。`stock_trail` は表示が有効な `stock` トレイルがあるときに 1 です。PC Mod は `Active` の `enabled=0` の場合、標準モデルと標準トレイルを維持し、ゲームイベントを購読しません。

| 関数 | 出力 |
| --- | --- |
| `scriptsaber_saber_mesh_v1` | 指定した手のローカル形状を定義順で返します。 |
| `scriptsaber_saber_name_v1` | メッシュ（`target=0`）またはトレイル（`target=1`）のソース内の名前を UTF-8 で返します。 |
| `scriptsaber_saber_material_v1` | 同じメッシュインデックスの静的材質。`color_source` は固定 sRGB `0` とプレイヤー色 `1`。`MaterialInfo.unlit` は `.unlit()` のとき `1`、照明を受ける既定の材質では `0`。全光学値、発光、Bloom、UV 縞の軸・繰り返し・2 色、色ノイズと法線ノイズの独立した距離・種を返します。 |
| `scriptsaber_saber_trail_v1` | トレイル定義を順に返します。`kind` は標準 `0`、リボン `1`、線 `2`。`visible` は表示指定、`paint.stops` は単色なら 1 点、グラデーションなら 2〜4 点で、各点に年齢・色の取得元・固定色が入ります。 |
| `scriptsaber_preview_scene_v1` | 画面のプレビュー矩形、プレビューカメラ、VR 模型のフィットと倍率範囲、メッシュ数、`visible`、速度、`studio`、`trail_count`、`grid_count`、表示する `hand` を返します。Studio の断面とテクスチャでは `visible=0` です。構造体は 128 バイトです。 |
| `scriptsaber_preview_grid_v1` | 現在のプレビューの線分を `grid_count` 本コピーします。容量の単位は線分数です。容量が足りなければ `SCRIPTSABER_BUFFER_TOO_SMALL` を返します。 |
| `scriptsaber_preview_mesh_v1` | `PreviewScene.mesh_count` の範囲でプレビュー形状を返します。ビューワーでは選択作品、Studio では表示ステップで選択した手の形状を返します。姿勢を頂点と法線に適用済みです。 |
| `scriptsaber_preview_material_v1` | 同じプレビュー用インデックスの材質。`unlit` の意味はアクティブメッシュの材質と共通です。フレームで変化した色を含みます。プレビューの sRGB 表示色はメッシュの `MeshInfo.color` にも入ります。 |
| `scriptsaber_preview_trail_v1` | `trail_count` の範囲で、プレビューでサンプリングした、遠方から手前への描画順のトレイルを返します。各頂点はプレビュー座標、RGB の sRGB 色、A の強度、別フィールドの Bloom アルファを持ちます。情報には発光と合成モードが入ります。 |
| `scriptsaber_set_preview_player_colors_v1` | 左手・右手のプレビュープレイヤー色を sRGB RGBA8 で設定します。下位バイトから R、G、B を読み、A は使いません。変更は次のステップでメッシュとトレイルに反映します。 |

位置は刃先方向を `+Z` とするメートル単位です。左手は X 鏡映と三角形の巻き順の反転を適用し、UV は共通です。共通調整の太さは XY、長さは Z に作用し、法線は逆倍率で補正して正規化します。法線は外向き、インデックスは Unity に合わせた表面の順、色は RGBA8 です。固定色の場合、下位バイトから R、G、B、A の順に sRGB の値が入ります。`MeshInfo.color` はプレビューの表示用の色です。アクティブメッシュの場合は静的な色を返します。ゲーム描画では `MaterialInfo.color_source` を使います。

Desktop・Web のプレビューと VR の材質サンプルは、ワールド座標の頂点に `lookAt(eye_m, target_m, up)` と透視投影を適用します。`fov_y_radians` は垂直画角、`near_m` と `far_m` はメートルです。VR 模型の基準は `fit_center_m` から Z の `fit_half_size_m` を引いた点です。`model_scale`（オフセット 88）は現在の等方縮尺。`model_zoom_min` と `model_zoom_max`（92 と 96）は初期縮尺に対する倍率の下限と上限で、アプリが入力を制限します。ペイン内のプレビューではこの 3 フィールドは 0 です。[視点と配置](rendering-contract.md#ビューワーと-studio-のプレビュー)

自作トレイルの `bottom_m`、`top_m`、`z_m`、線幅 `width_m`、`duration_s`、`opacity` は共通調整適用済みです。標準トレイルの `length_scale`、`duration_scale`、`opacity_scale` は、ホストが元の寸法・寿命・透明度に掛けます。標準を含むトレイルの `has_color_override=1` はユーザー指定色を意味します。指定色を解除すると元の色、停止色、フレームによる色の変更が有効になります。

ソースタブは `scriptsaber_push_input_v1` から選べます。ホストは通常の入力・描画・I/O を継続します。`studio=1` はソースワークスペースの評価結果を、`studio=0` は選択中の作品を表示します。どちらの 3D プレビューにも `preview_*` の形状・材質・トレイルを使います。作品の色はスイングの速度とイベントタブの試射履歴で評価します。XY 断面とテクスチャは UI メッシュに含まれ、材質の球は `preview_*` で渡します。ソースタブでホストが合成する 3D の矩形は、枠内の表示モード帯より下を指します。`scriptsaber_viewer_state_v1` の読み取り用フィールド `source.displayMode` は、選択中のステップに応じて `preview`（3D 表示）、`section`（XY 断面）、`texture`（テクスチャ）、`material`（材質）のいずれかです。

オフセット 120 の `grid_count` は線分数、124 の `hand` は表示の選択（0 = 両手、1 = 右、2 = 左）です。`PreviewGridLine` は 32 バイトで、両端をメートル単位の XYZ、色を sRGB RGBA8 で返します。`mark=1` の先頭 2 本は Z = 0 と Z = 1 m の基準線です。部位フォーカス・分離表示、断面、テクスチャ、材質、面積のない描画矩形では線分数が 0 です。VR では模型が空の場合も 0 です。

PC Mod はフィット境界の X 半寸法から、グリッドをセイバーとトレイルの最大奥行きより後方に置きます。

ソースタブ上部で保存ファイル名を編集できます。「保存」は `SaveSource` の成功後に保存した作品を選び、同じタブで編集を続けられます。選択が変更された場合は `SaveState` を要求します。未保存の本文は作品 ID ごとのセッション内ドラフトとして保持し、「戻す」で保存済みの本文を読み直します。保存に失敗した場合は再試行できます。AI タブと File メニューのセッション TOML はクリップボード要求を使います。編集中の本文とプレビューの試射はゲーム側の履歴やアクティブ形状から独立しています。

## 曲内通知とフレーム評価

`scriptsaber_notify_game_v1` は非負の曲内秒 `time_s` と通知を受け取ります。同時刻も到着順に渡します。成功カット `1`、方向違い `2`、手違い `3`、ボム切断 `4` は切った手の指定が必要です。コンボ更新 `0` とフルコンボ成立 `5` は `Song=2` を指定します。コンボ更新の `value` は現在のコンボ数です。他の通知の `value` と `reserved` は `0` です。コンボ通知はすべての値を順番に渡します。`scriptsaber_song_time_v1` は最後に受理した通知の曲内秒を返します。

通知は有効な組み込みイベントを記録し、選択作品の各パーツの条件をそれぞれ判定します。無効なイベント種別は回数 0、経過時間が正の無限大で、`latest()` の候補にも入りません。無効な期間に届いた種別の通知は加算しません。有効設定の切替は、発火回数を変えずに現時点での条件の真偽を更新します。同じ作品とフレームプログラムを維持すると発火履歴を引き継ぎます。作品を切り替えると、現在の組み込みイベントとコンボを参照し、作者定義の発火回数を 0 から始めます。再スタートとシークでは `scriptsaber_reset_song_v1` を呼び、イベントとトレイル姿勢の履歴を初期化します。Studio は試射時計の現在時刻までの通知を同時刻の入力順も保って再現し、手ごとの速度と合わせて `.onFrame` を評価します。スイングの停止中も試射時計は進みます。[イベントの評価規約](part-events.md)

`scriptsaber_evaluate_frame_v1` は評価時刻、手の速度 m/s、手を `ScriptSaberFrameSample` で受け取ります。`Active` では最後の通知以後の曲内秒、`Preview` では Viewer または Studio の試射時計の秒を渡します。描画評価は履歴を進めません。返す配列は `target=0` がメッシュ、`target=1` がトレイルで、`index` は指定した中身の配列を指します。順番に色を適用し、対象に更新がなければ静的な材質の色を使います。イベント条件またはハンドラの評価失敗は `InvalidSource` です。

`scriptsaber_song_context_v1` はフレーム入力に対する組み込みイベントの 5 種の経過秒・回数、直近の種別、コンボ数を返します。イベント個別設定を適用し、評価や履歴の更新は行いません。

## トレイル断面と色

`scriptsaber_trail_geometry_v1` は中身の種類、手、トレイル番号の組ごとに姿勢履歴を管理します。`TrailFrame.time` には描画時計の秒を、`bottom` と `tip` には刃元と刃先のワールド座標を渡します。投影を使う場合は、行優先のワールド→クリップ行列と画素幅・高さを渡します。`projection=NULL` またはいずれかの寸法が非正ならワールド基準で分割します。描画時刻が逆行すると履歴を破棄し、非有限の時刻は次回の帯を分離します。`scriptsaber_trail_pose_count_v1` は組ごとの姿勢数を返し、`scriptsaber_reset_trails_v1` は指定種類の両手の姿勢履歴だけを消します。

断面は古い順です。`first` / `second` はリボンの両端または線の中心位置で、線の幅を付ける向きには `direction` とカメラを使います。`age` は新しい側 0、古い側 1、`intensity` は `(1-age) * opacity`、`joins_previous` が 1 のときに直前の断面と接続します。標準トレイルと非表示のトレイルは空です。サイズ照会は NULL と容量 0 を渡し、履歴を更新しません。容量不足も履歴は変えず、必要数を返します。`scriptsaber_trail_pose_count_v1` は手とトレイルの番号を指定して、現在保持している実姿勢の数を返します。実際に姿勢を記録するときは、有効なポインターを渡します。断面がまだない初回姿勢も、有効なポインターなら容量 0 で記録できます。

`scriptsaber_trail_colors_v1` に中身の種類とトレイル番号、フレーム入力、指定の手のプレイヤー色 RGBA8 と `age` の配列を渡します。各 `age` に対するフレーム更新適用済みの sRGB 色と Bloom アルファを返します。フレーム入力に NULL を渡すと静的なトレイル色を使います。描画時に `intensity` を被覆または加算の強度に使い、Bloom アルファにも掛けます。透明の合成モードは `Additive=0`、`Alpha=1` です。[描画と合成の規約](rendering-contract.md)
