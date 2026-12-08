# 統合ランタイム C ABI v1

`ffi/include/scriptsaber.h` が Windows DLL と WASM の共通 ABI です。ビューワーは作品一覧・調整・イベントのタブと 3D プレビューを左右に並べます。幅が高さより小さい場合は、上にプレビュー、下にタブを置きます。既定の表示言語は英語です。デスクトップのライブ操作とバッチ操作も、画面入力と同じセッションを使います。

## 呼び出し順序とメモリ

1. `scriptsaber_create_v1` に `Vr=0`、`Desktop=1`、`Web=2` のいずれかを渡して、セッションハンドルを受け取ります。
2. `scriptsaber_set_viewport_v1` に論理幅・高さと、物理画素を論理画素で割った DPI 倍率を渡します。論理寸法は各 `1..=16384`、DPI 倍率は `0.25..=8` です。
3. 必要に応じて作品一覧と状態を登録します。入力を `scriptsaber_push_input_v1` でキューに積み、`scriptsaber_step_v1` に前回からの経過秒を渡します。最初の `step` で UI 描画データを生成します。
4. 世代番号を使って描画データを更新し、`scriptsaber_poll_action_v1` で I/O 要求を取り出して処理します。処理結果を `scriptsaber_complete_io_v1` で返した後に `step` を実行します。
5. 終了時は `scriptsaber_destroy_v1` を呼びます。ハンドルは `uint32_t` で `0` は無効です。破棄済みハンドルの呼び出しは `InvalidState` です。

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

Desktop では `scriptsaber_studio_command_v1(handle, command, command_length, source, source_length, json, capacity, count)` で Studio を操作できます。`command` は UTF-8 の `open`、`diagnostics`、`steps`、`step N`、`step last`、`view 3d`、`view section`、`view texture` のいずれかです。`open` にはホストが読んだ UTF-8 の本文を `source` で渡します。その他の操作では `source_length=0` です。

応答は成功時に `{"ok":true,"result":…}`、Studio が閉じている場合などのコマンドエラー時に `{"ok":false,"error":"…"}` です。`count` は UTF-8 応答のバイト数です。`BufferTooSmall` では Studio の状態を変えず、`count` をもとに同じコマンドを再度呼び出せます。成功後は `scriptsaber_step_v1` で描画データを更新します。

| コマンド | `result` |
| --- | --- |
| `open` | 診断件数 `diagnostics`、ステップ数 `steps`、選択位置 `stop`。 |
| `diagnostics` | `line`、`column`、`severity`、`message`、UTF-8 バイト範囲の `start`・`end` を含む配列。行と列は 1 始まり。 |
| `steps` | 選択位置 `stop` と、番号 `stop`、操作名 `operation`、対象 `target` などを持つ `steps` 配列。 |
| `step` | 選択後の `stop`。 |
| `view` | `displayMode`（`preview`、`section`、`texture`、`material`）。 |

`scriptsaber_sync_catalog_v1` に UTF-8 JSON 配列 `[{"id":"saber.scriptsaber","name":"日本語の剣"}]` を渡します。`id` はホストが割り当てる一意の識別子で、最大 4096 バイトです。`name` は一覧表示で使用し、最大 512 バイトの 1 行に整えます。登録順で表示し、先頭に標準セイバー `builtin/stock` と内蔵作例 5 本が入ります。`builtin/` で始まる ID は本体が管理します。外部作品は最大 4096 件、入力 JSON は最大 2 MiB です。

外部作品の本文を `scriptsaber_register_catalog_source_v1` に渡すと、`meta` の `title` と `author`、Content ID を一覧に反映します。本文が無効な場合は `InvalidSource` が返り、ファイル名で行を表示します。`scriptsaber_catalog_list_v1` は `id`、`name`、`title`、`author`、`contentId`、`builtin` の配列を UTF-8 JSON で返します。タイトルが空なら表示には `name` を使います。登録済みの作品 ID を `scriptsaber_select_source_v1` で指定すると全体に、`scriptsaber_select_part_v1` では `All=0`、`Blade=1`、`Grip=2`、`Trail=3` の選択範囲に適用します。標準本体の選択は刃と柄を同時に切り替え、トレイルは独立に選べます。

外部作品を選ぶと `ReadSource` がキューに積まれます。成功した読み込みには `.scriptsaber` の本文バイト列を返します。コアで読み込めない場合は `InvalidSource` が返り、作品一覧の選択と診断を保持します。他の部品にも使われていない作品の古い読み込み結果は受領後に破棄します。使用中の外部作品の本文登録でも、該当する部品の定義を最新にします。

`scriptsaber_save_source_v1` に外部 ID と UTF-8 本文（最大 65536 バイト）を渡すと `SaveSource` が積まれ、要求 ID を返します。ホストは結果を返した後、必要に応じて `sync_catalog` と `select_source` で新規・更新ファイルを画面へ反映します。保存先はホストが管理するフォルダーから解決します。本体は ID をファイルパスへ変換しません。部分的な編集中の本文も保存できます。

`scriptsaber_load_state_v1` は `SaveState` の UTF-8 JSON を受け取ります。設定と個々の調整値では、省略フィールドに初期値が入り、未知のフィールドがあると `InvalidArgument` を返します。PC Mod と Windows デスクトップは、保存済みの設定の読み込みに失敗すると初期状態で始まります。設定 JSON にソース本文は含めません。形式の例を次に示します。

```json
{
  "version": 1,
  "language": "ja",
  "parts": ["builtin/stock", "builtin/stock", "sample.scriptsaber"],
  "adjustments": {},
  "events": [true, true, true, false, true],
  "label": ""
}
```

`parts` の順は刃、柄、トレイルです。`adjustments` は Content ID をキーとし、`builtin/stock` は標準の調整用キーです。Content ID は BOM を除き、改行を LF にそろえ、末尾に LF を一つだけ残した UTF-8 の SHA-256 を小文字の 16 進数にした値です。調整の各値は `thickness`、`length`、`trailLength`（いずれも 50〜200%）、`trailOpacity`（0〜200%）、`trailColor`（RGB バイト配列または `null`）、`trailVisible`、`parameters`（パラメーター名から規定単位の数値への対応）です。`events` は成功カット、方向違い、手違い、ボム切断、フルコンボ成立の順です。`label` は最大 512 バイトの 1 行です。`scriptsaber_viewer_state_v1` は編集状態の `settings`、`partContentIds`、選択範囲の `target`、選択中のタブ `page`（`sabers`・`adjustments`・`events`）、そのタブの一覧のスクロール量 `scroll`（論理ピクセル）、ヘッダーに表示する `status` を JSON で返します。スイング状態の `swingPlayback` は停止時に `null`、再生中に `{"bpm":15.0,"phase":0.25}` のように BPM と周期内の位相（0 以上 1 未満）を返します。子画面を開いている間は `studio` に同じ形式の `swingPlayback` と、本文、診断件数、表示ステップ、スイングと独立した試射時刻 `previewTime` などが入ります。子画面を閉じると `studio` は `null` になります。ビューワーの **Save（保存）** で保存を要求し、入出力の結果をヘッダーに表示します。タブ、スイング、長軸回転は画面が持つ一時状態で、SaveState には含めません。

| `ActionInfo.kind` | 要求のペイロード | 成功時に返すデータ |
| --- | --- | --- |
| `1` `ChooseFolder` | 空 | 空。PC Mod はゲームフォルダーの一覧を再取得し、デスクトップは選択したフォルダーを `sync_catalog` で登録する。 |
| `2` `ReadSource` | ID の UTF-8 | `.scriptsaber` の本文 |
| `3` `SaveState` | 設定 JSON | 空 |
| `4` `ReadClipboard` | 空 | UTF-8 テキスト |
| `5` `WriteClipboard` | UTF-8 テキスト | 空 |
| `6` `SaveSource` | `{"id":"…","source":"…"}` の UTF-8 JSON | 空 |

`poll_action` は FIFO で `id`、`kind`、`byte_count` を返します。`Ok` の時点でキューから取り出し、同じ要求 ID を 1 回だけ完了できます。空のペイロードは容量 `0` の呼び出しで受領できます。キューが空なら `NotFound` です。完了コードは `Success=0`、`Canceled=1`、`Failed=2` です。失敗時は任意で UTF-8 の詳細を返せます。キューと取り出し済みの未完了要求を合わせた上限は 128 件です。

## 入力とフレーム更新

入力イベントの `x,y` は画面全体の左上を `(0,0)`、右下を `(1,1)` とする正規化座標です。ドラッグ中に画面から出た場合も範囲外の位置を渡せます。スクロールの `value` は論理画素単位で、正方向が下です。ウィンドウがフォーカスを失った場合は `FocusLost` を送ります。`reserved` は `0` を指定します。

`SCRIPTSABER_INPUT_ROTATION_AXIS`（種別 `8`）は、パネルを指すコントローラーの横軸を各フレームの `step` の前に渡します。`x,y` はパネル上の照準、`value` は左を負、右を正とする有限の軸値（`-1..1` に制限）、`code` とテキスト長は `0` です。各 `step` は最後の軸入力をその呼び出しの経過秒で積分します。照準がパネル外、軸入力がない、または入力後に `FocusLost` を受けた場合、角度は進みません。絶対値 0.2 以下はデッドゾーンで、0.2 から 1.0 までの倒し量に比例して最大 180°/秒で、ドラッグと同じ局所 +Z 周りの角度を更新します。

キー操作はヘッダーに定義した操作コードで送ります。文字入力と IME 確定は `Text` で、IME 変換中の文字列は `Preedit` で渡します。IME 状態を消すときは空の `Preedit` を送ります。この 2 種類だけ UTF-8 のペイロードを取り、上限は 65,536 バイトです。Studio の本文では `SelectLeft` などで選択範囲を伸ばし、Copy と Cut はその範囲、Paste は選択範囲またはカーソル位置に作用します。ビューワーのラベルは 512 バイトの一行に整形し、Copy はその欄全体を扱います。

`StepInfo.flags` のビット 0 は UI メッシュ、ビット 1 はプレビュー状態の更新を示します。`mesh_generation` は UI の再生成、`atlas_generation` はページへの字形追加、`scene_generation` はプレビューの変更で進みます。`pending_actions` は未受領の要求数、`text_focused` は IME の入力先の有無、`atlas_pages` は利用可能なページ数です。前回の呼び出しからの実時間を有限かつ非負の秒数で渡します。ランタイムは Studio の時計と再生中の姿勢に経過分を反映してから、その呼び出しの入力を取り込みます。

## 2D 描画

`scriptsaber_ui_mesh_v1` のインデックスは `uint32_t` で頂点配列全体を参照します。バッチは順番に描画し、各バッチの `index_offset .. index_offset + index_count` を使います。各バッチは矩形または線分の四角形を 2 三角形ずつ（頂点順 `a,b,c,a,c,d`）格納します。四隅の色と種類は共通です。曲面ホストはこの単位で辺を分割し、位置と UV を補間します。座標は左上原点の論理画素で、三角形は画面上で時計回りです。各 `clip_rect` は `[left, top, right, bottom)` です。平面ホストは物理画素へ換算したシザー、曲面ホストは補間した論理座標によるクリップを使えます。色は下位バイトから R、G、B、A の RGBA8 で、sRGB・ストレートアルファです。

| `UiVertex.kind` | 描画 |
| --- | --- |
| `0` | 単色。`atlas_page` は `UINT32_MAX`。 |
| `1` | SDF。バッチの `atlas_page` で R8 テクスチャを選択し、左上原点の `uv` で線形補間する。 |
| `2` | テクスチャ用の予約値。 |

`scriptsaber_ui_atlas_v1` は各ページの世代、1024×1024 の R8 行優先データを返します。画素は上の行から並び、行のパディングはありません。画面に必要になった字形を順次追加し、既存の UV はセッション中保持します。`atlas_generation` が変わったらページごとの世代を照会し、変更したページだけアップロードできます。R8 は線形の UNORM として読みます。

字形の内側ほど値が大きく、`UiVertex.sdf_params` は `[距離の片側幅（テクセル）, エッジ閾値]` です。現在は `[5, 0.5]` です。サンプル値を `s`、閾値を `e` として `w = max(0.5 * fwidth(s), 1.0 / 255.0)` とし、`smoothstep(e - w, e + w, s)` を頂点色のアルファに乗算します。

埋め込み OTF は Noto Sans Mono CJK JP Regular です。このファイルの Unicode `cmap`、`hmtx`、CFF1 Type 2 アウトラインから字形・送り幅を取得します。未収録の Unicode スカラー値には同フォントの U+FFFD を使います。フォント配布時の著作権表示と利用条件は `app/assets/OFL-1.1.txt` にあります。

## アクティブセイバーとプレビュー

`Left=0`、`Right=1` を指定して `scriptsaber_active_saber_v1` からメッシュ数、トレイル数、標準本体の指示、標準トレイルの表示指示、イベント有効マスクを取得します。ビューワーのキメラ選択と Content ID ごとの調整は両手で共有し、形状とフレーム更新は手ごとに取得します。標準本体が必要な場合、ホストが `stock_body_length_scale` と `stock_body_thickness_scale` を元の形状に掛けます。外部の刃が使用可能になるまで、標準本体を使います。標準トレイルと複数の自作トレイルは同時に選択できます。

| 関数 | 出力 |
| --- | --- |
| `scriptsaber_active_mesh_v1` | 指定した手のローカル形状。インデックスは刃のメッシュに続いて柄のメッシュを各作品の定義順に並べます。標準本体はホスト自身が描画するため配列外です。 |
| `scriptsaber_active_name_v1` | メッシュ（`target=0`）またはトレイル（`target=1`）のソース内の名前を UTF-8 で返します。組み込み標準トレイルの名前は `stock` です。 |
| `scriptsaber_active_material_v1` | 同じメッシュインデックスの材質。`color_source` は固定 sRGB `0` とプレイヤー色 `1`。全光学値、発光、Bloom、UV 縞の軸・繰り返し・2 色、色ノイズと法線ノイズの独立した距離・種を返します。 |
| `scriptsaber_active_trail_v1` | 選択した作品のトレイルを定義順に返します。`kind` は標準 `0`、リボン `1`、線 `2`。`visible` は表示指定、`paint.stops` は単色なら 1 点、グラデーションなら 2〜4 点で、各点に年齢・色の取得元・固定色が入ります。 |
| `scriptsaber_preview_scene_v1` | 画面のプレビュー矩形とカメラ、中心と倍率、メッシュ数、3D 領域の有無を示す `visible`、速度、`studio`、`trail_count` を返します。Studio の XY 断面とテクスチャでは `visible=0` です。構造体は 88 バイトです。 |
| `scriptsaber_preview_mesh_v1` | `PreviewScene.mesh_count` の範囲でプレビュー形状を返します。ビューワーでは調整済みの右手の形状、標準本体を明示選択した場合は代表形状を返します。Studio では表示ステップの左右の形状を返します。両方とも姿勢を頂点と法線に適用済みです。 |
| `scriptsaber_preview_material_v1` | 同じプレビュー用インデックスの材質。フレームで変化した色を含みます。プレビューの sRGB 表示色はメッシュの `MeshInfo.color` にも入ります。 |
| `scriptsaber_preview_trail_v1` | `trail_count` の範囲で、プレビューでサンプリングした、遠方から手前への描画順のトレイルを返します。各頂点はプレビュー座標、RGB の sRGB 色、A の強度、別フィールドの Bloom アルファを持ちます。情報には発光と合成モードが入ります。 |
| `scriptsaber_set_preview_player_color_v1` | ビューワーの右手のプレイヤー色を sRGB RGBA8 で設定します。下位バイトから R、G、B を読み、A は使いません。変更は次のステップでメッシュとトレイルに反映します。 |

位置は刃先方向を `+Z` とするメートル単位です。左手は X 鏡映と三角形の巻き順の反転を適用し、UV は共通です。共通調整の太さは XY、長さは Z に作用し、法線は逆倍率で補正して正規化します。法線は外向き、インデックスは Unity に合わせた表面の順、色は RGBA8 です。固定色の場合、下位バイトから R、G、B、A の順に sRGB の値が入ります。`MeshInfo.color` はプレビューの表示用の色です。アクティブメッシュの場合は静的な色を返します。ゲーム描画では `MaterialInfo.color_source` を使います。

プレビューは 2D UI の後に指定矩形へ深度付きで描画します。カメラは `eye` から原点を向き、`up`、垂直画角（ラジアン）、近・遠クリップ面を使います。モデル位置を `(position - center_m) * scale_from_meters` で撮影空間へ変換します。`scale_from_meters` は自動フィットが決める単位変換係数です。[視点と配置](rendering-contract.md#ビューワーと-studio-のプレビュー)

自作トレイルの `bottom_m`、`top_m`、`z_m`、線幅 `width_m`、`duration_s`、`opacity` は共通調整適用済みです。標準トレイルの `length_scale`、`duration_scale`、`opacity_scale` は、ホストが元の寸法・寿命・透明度に掛けます。標準を含むトレイルの `has_color_override=1` はユーザー指定色を意味します。指定色を解除すると元の色、停止色、フレームによる色の変更が有効になります。

Studio は `scriptsaber_push_input_v1` でビューワーの Studio ボタンを操作して開きます。ホストは通常の入力・描画・I/O を継続します。`studio=1` は編集セッションを、`studio=0` はビューワーの選択を表示します。どちらの 3D プレビューにも `preview_*` の形状・材質・トレイルを使います。ビューワーの色にはスイングの速度と空のイベント履歴を使います。Studio の XY 断面とテクスチャは UI メッシュに含まれ、材質の球は `preview_*` で渡します。`scriptsaber_viewer_state_v1` の `studio.displayMode` は `preview`（3D 表示）、`section`（XY 断面）、`texture`（テクスチャ）、`material`（材質）のいずれかです。

Studio の「保存して適用」は `SaveSource` の成功後にビューワーへ戻り、同じ作品を選んだ状態の `SaveState` を要求します。失敗時は子画面で再試行できます。AI プロンプト、回答、TOML は既存のクリップボード要求を使います。Studio の時刻、試射、編集中の本文はゲーム側の通知履歴やアクティブ形状と独立しています。

## 曲内通知とフレーム評価

`scriptsaber_notify_game_v1` は非負の曲内秒 `time_s` と通知を受け取ります。同時刻も到着順に渡します。成功カット `1`、方向違い `2`、手違い `3`、ボム切断 `4` は切った手の指定が必要です。コンボ更新 `0` とフルコンボ成立 `5` は `Song=2` を指定します。コンボ更新の `value` は現在のコンボ数です。他の通知の `value` と `reserved` は `0` です。コンボ通知はすべての値を順番に渡します。`scriptsaber_song_time_v1` は最後に受理した通知の曲内秒を返します。

通知は有効な組み込みイベントを記録し、選択された各パーツの条件をそれぞれ判定します。無効なイベント種別は回数 0、経過時間が正の無限大で、`latest()` の候補にも入りません。無効な期間に届いた種別の通知は加算しません。有効設定の切替は、発火回数を変えずに現時点での条件の真偽を更新します。同じ作品・同じフレームプログラムを維持した部品は発火履歴を引き継ぎます。新しい部品は現在の組み込みイベントとコンボを参照し、作者定義の発火回数を 0 から始めます。再スタートとシークでは `scriptsaber_reset_song_v1` を呼び、イベントとトレイル姿勢の履歴を初期化します。Studio は試射時計の現在時刻までの通知を同時刻の入力順も保って再現し、手ごとの速度と合わせて `.onFrame` を評価します。スイングの停止中も試射時計は進みます。[イベントの評価規約](part-events.md)

`scriptsaber_evaluate_frame_v1` は最後の通知以後の曲内秒、手の速度 m/s、手を `ScriptSaberFrameSample` で受け取ります。描画評価は履歴を進めません。返す配列は `target=0` がメッシュ、`target=1` がトレイルで、`index` はそれぞれアクティブ配列のインデックスです。順番に色を適用し、対象に更新がなければ静的な材質の色を使います。イベント条件またはハンドラの評価失敗は `InvalidSource` で、通知の部分適用や描画用更新の部分出力はありません。

`scriptsaber_song_context_v1` はフレーム入力に対する組み込みイベントの 5 種の経過秒・回数、直近の種別、コンボ数を返します。イベント個別設定を適用し、評価や履歴の更新は行いません。

## トレイル断面と色

`scriptsaber_trail_geometry_v1` は手とアクティブトレイルの番号で姿勢履歴を管理します。`TrailFrame.time` には描画時計の秒を、`bottom` と `tip` には刃元と刃先のワールド座標を渡します。曲内通知の時刻との同期は不要です。投影を使う場合は、行優先のワールド→クリップ行列と画素幅・高さを渡します。`projection=NULL` またはいずれかの寸法が非正ならワールド基準で分割します。描画時刻が逆行すると履歴を破棄し、非有限の時刻は次回の帯を分離します。`scriptsaber_reset_trails_v1` は姿勢履歴だけを消します。

断面は古い順です。`first` / `second` はリボンの両端または線の中心位置で、線の幅を付ける向きには `direction` とカメラを使います。`age` は新しい側 0、古い側 1、`intensity` は `(1-age) * opacity`、`joins_previous` が 1 のときに直前の断面と接続します。標準トレイルと非表示のトレイルは空です。サイズ照会は NULL と容量 0 を渡し、履歴を更新しません。容量不足も履歴は変えず、必要数を返します。`scriptsaber_trail_pose_count_v1` は手とトレイルの番号を指定して、現在保持している実姿勢の数を返します。実際に姿勢を記録するときは、有効なポインターを渡します。断面がまだない初回姿勢も、有効なポインターなら容量 0 で記録できます。

`scriptsaber_trail_colors_v1` にアクティブトレイルの番号、フレーム入力、指定の手のプレイヤー色 RGBA8 と `age` の配列を渡します。各 `age` に対するフレーム更新適用済みの sRGB 色と Bloom アルファを返します。フレーム入力に NULL を渡すと静的なトレイル色を使います。描画時に `intensity` を被覆または加算の強度に使い、Bloom アルファにも掛けます。透明の合成モードは `Additive=0`、`Alpha=1` です。[描画と合成の規約](rendering-contract.md)
