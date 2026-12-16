# 統合ランタイム C ABI 契約

Windows DLL（`scriptsaber.dll`）と WebAssembly（`scriptsaber.wasm`）が共有する単一窓口 `scriptsaber`（`crates/ffi`）の呼び出しプロトコル・所有権・不変条件。

**型レイアウト・定数値・関数シグネチャ・オフセットの正本は [`crates/abi`](../../crates/abi) およびそこから生成される `include/scriptsaber.h`・C#・JS 宣言とする。** ABI 変更時の再生成と検査は [ABI 宣言の生成と検査](../guides/commands.md#abi-宣言の生成と検査) を参照する。

---

## 1. 接続経路とバイナリ共有

- **Windows（PC Mod / Desktop）**：同じリリースには同一内容の `scriptsaber.dll` を同梱し、`cdecl` で呼び出す。Desktop は実行ファイルと同じフォルダーの DLL をロードする。PC Mod はゲーム直下の `Libs/Native/scriptsaber.dll` を明示パスで読み込み、プラグイン本体 `Plugins/ScriptSaber.dll` とディレクトリを分ける。C# 相互運用は `mod/InteropSmoke` で継続検証する。
- **Web（WASM）**：同一クレートの `scriptsaber.wasm` をロードする。線形メモリの確保・解放には `scriptsaber_alloc_v1`（16 バイト境界）／`scriptsaber_free_v1`（確保時と同サイズで 1 回解放）を使い、メモリ拡張後は JS 側の `TypedArray` / `DataView` を再取得する。

---

## 2. セッションライフサイクルと呼び出し順序

1. `scriptsaber_create_v1(host_kind)` でセッションハンドル（`uint32_t`、`0` は無効）を取得する。
2. `scriptsaber_set_viewport_v1` でペインごとの論理寸法（`1..=16384`）と DPI 倍率（`0.25..=8`）を設定する。
3. 必要に応じてカタログ・状態・派生版を登録し、`scriptsaber_push_input_v1` で入力を積んで `scriptsaber_step_v1(dt_s)` を呼ぶ（初回 `step` で UI 描画データが生成される）。
4. `StepInfo` の世代番号（`mesh_generations`・`atlas_generation`・`scene_generation`・`preview_content_generation`）に応じて描画データを取得し、`scriptsaber_poll_action_v1` で取り出した I/O 要求を処理して `scriptsaber_complete_io_v1` で返したのち `step` を回す。
5. 終了時は `scriptsaber_destroy_v1` で破棄する（破棄済みハンドルの呼び出しは `InvalidState`）。

---

## 3. メモリ所有権・バッファ契約・スレッド規則

- **呼び出し側所有**：出力バッファは原則呼び出し側が確保・所有する。容量・長さは `uint32_t`（配列は要素数、UTF-8・R8 はバイト数、UTF-8 に終端 NUL なし）。
- **2 パスサイズ照会**：データ容量 `0`・データポインター `NULL`・有効な結果構造体ポインターで呼ぶと必要サイズが得られる。容量不足時は `BufferTooSmall` を返し、結果構造体に必要サイズを書いたうえで **データ配列と内部状態を一切変更しない**（空結果ではサイズ照会も `Ok`）。
- グリッドは `scriptsaber_preview_grid_lines_v1` の `count` に必要な線の本数を返す。`PreviewScene.grid_count` で先に確保した場合は、同じシーンの実コピーで本数が一致する。
- **直列化とメモリ安全**：同一セッションでのサイズ照会と実コピーの間に状態を変える呼び出しを挟まない。入力・出力・結果構造体のメモリ領域が重ならないことと、十分なアラインメント・有効期間は呼び出し側が保証する。C# の配列ピン留めはネイティブ呼び出し中のみとする。
- **スレッド規則**：ゲーム内ビューワーは Unity メインスレッドで入力・I/O・描画更新を順に実行する。通常ソロの実行セッションは曲開始時に最新の設定・ソースを読み込み、曲シーン離脱時に破棄する。

---

## 4. サブシステム別の契約要点

### ソースの値編集入力

Desktop と Web は F2 を `KEY_EDIT_VALUE` として渡す。移動・押下・解放・スクロール時の `InputEvent.code` はイベント時点の修飾キーを表し、`POINTER_CTRL` と `POINTER_SHIFT` のビット和とする。修飾なしは 0 とする。

### 非同期 I/O キューとコマンド操作

- `poll_action` は FIFO で要求を取り出し、`Ok` の時点でキューから消費する。各要求 ID は 1 回だけ `complete_io`（`Success` / `Canceled` / `Failed`）で完了できる。未受領＋未完了の上限は **128 件**。完了データが入出力上限を超える場合は受領前に拒否する。受領後に本文の構文エラーなどが判明した場合は ID を消費済みなので、再試行には新しい要求が必要。
- `SaveSource` は `id` と `source` を持つ JSON。Web だけは `intent` が必須で、編集元 ID と保存先が完全一致するときは `update`、それ以外は `create`。`update` には下書き作成時の比較元ソースを文字列 `base` として含める。元 ID を渡さない `scriptsaber_save_source_v1` は Web では常に `create` になる。確定時に新規の同名衝突・更新先の消失・別タブによる更新競合を検出した場合は `Failed` を返す。
- `scriptsaber_studio_command_v1` は UTF-8 JSON（`{"ok":true,"result":...}` / `{"ok":false,"error":...}`）を返す。`BufferTooSmall` ではワークスペース状態を変えない。
- `sync_catalog` は派生版を保持する。Desktop・Web は派生ファイルの一覧を最後まで取得できた場合に `scriptsaber_sync_adjusted_v1(handle, json, length)` へ現存する親 Content ID の JSON 配列（最大 2 MiB）を渡す。本文が読めない項目も ID を含める。一覧から消えた派生版だけを解除し、選択中なら親に戻す。空配列は全解除。不正な ID は変更前に拒否する。
- 状態 JSON（`load_state`）は省略フィールドに既定値を適用し、未知フィールドは `InvalidArgument` で拒否する。ソース登録・保存の本文上限は 65,536 バイト、カタログ JSON・クリップボードテキストは 2 MiB。

### 2D ベクター UI と動的 SDF アトラス

- `scriptsaber_ui_mesh_v1` は左上原点・論理画素・時計回りの三角形列を返す。バッチ内の図形は **四角形単位（2 三角形：`a,b,c,a,c,d`、四隅の色・種別共通）** で格納するため、曲面ホストはこの単位で辺を細分化して位置・UV を補間できる。
- `UI_PANEL` と字形のシアーは頂点 `pos` に反映済み。`clip_rect` は `[left, top, right, bottom)` で、平面ホストはシザー、曲面ホストは補間論理座標でクリップする。色は sRGB ストレートアルファ RGBA8。
- `scriptsaber_ui_atlas_v1` は 1024×1024 行優先・パディングなしの線形 R8（UNORM）ページを返す。字形はオンデマンド追加され、既登録 UV はセッション中不変。SDF 描画は `s`（サンプル値）・`e`（閾値）に対し `w = max(0.5 * fwidth(s), 1/255)`、`alpha *= smoothstep(e - w, e + w, s)` を使う。同梱フォント（既定 Noto Sans Mono CJK JP Regular、OFL 1.1）はビルド時差替可。

### `Active` / `Preview` 分離・曲内通知・トレイル履歴

- セイバー参照 API は `content_kind`（`Active=0`：プレイ用選択作品＋曲履歴、`Preview=1`：画面表示ステップ＋試射履歴）で両者を厳格に分離する。`Active` で `enabled=0` のとき PC Mod は標準モデルを維持しゲームイベントを購読しない。
- `scriptsaber_notify_game_v1` は非負の曲内秒と到着順をそのまま渡す（コンボ更新は中間値も省略せず渡す）。リスタート・シーク時は `scriptsaber_reset_song_v1` でイベント履歴とトレイル姿勢履歴を初期化する。`evaluate_frame` は履歴を進めない。
- `scriptsaber_trail_geometry_v1` は `(content_kind, hand, trail_index)` ごとに姿勢履歴を保持する。`TrailFrame` は観測秒、ワールド座標の刃元（m）、ローカル +Z を刃方向へ写すワールド回転の四元数（x, y, z, w）を渡す。描画時刻が逆行すると履歴を破棄し、非有限時刻は次帯を分離する。サイズ照会（`NULL`・容量 0）および容量不足時は履歴を更新しない（初回姿勢の記録には有効ポインターを渡す）。
- `scriptsaber_particle_geometry_v1` は `(content_kind, hand)` ごとに最大 256 粒を保持する。`TrailFrame` に秒・原点・回転、`ParticleCamera` に同一空間の位置・右・上・視線の直交基底、`speed` にハンドラ用速度（m/s）、`player_color` にトレイルと同じ色を渡す。Preview で frame が null の場合、配置済みのスイング姿勢・速度・プレイヤー色とプレビュー時刻を使用し、非表示の手は 0 粒を返す。初回は連続放出の起点とし、未消費のバーストを反映する。曲リセット・時刻逆行・作品切替・Active 無効化で該当履歴を初期化する。
- `ParticleCounts` は加算・透過の粒数を返す。合計 N 粒に対し呼び出し側が `ParticleVertex` 4N 個と先頭基準の u32 インデックス 6N 個を用意する。両方 null・容量 0 で照会し、不足時は `BufferTooSmall` と必要粒数を返す。照会・不足時は履歴も出力配列も変えない。0 粒でも両配列を渡して成功させると時刻を確定する。
- 加算の後にカメラから遠い順で透過を格納する。頂点は位置、UV（±1）、発光倍率込み Linear RGB、マスク適用前の強度、Bloom 重み、形状 ID（soft / circle / diamond / spark / ring の順に 0〜4）。[合成契約](rendering-contract.md#6-パーティクル描画と合成契約)に従う。
