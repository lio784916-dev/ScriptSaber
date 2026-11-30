# マイルストン B1：Studio Web 3D プレビュー本実装とライブ制御

マイルストン A（`02bcb30`）の縦長プレビューと、直近で組み込んだマイルストン B1 骨格（`tools/Studio/web/`）をもとに、Studio Web 版の 3D プレビュー本実装と動的シミュレーション操作を仕上げる。

Bloom の再現は表面描画の後続とするため、本マイルストンでは対象外とする。また、ステップ実行・旧版表示・2D 断面と制御点ドラッグは後続（B2）、AI 相談・貼り付け・TOML 共有・GitHub Pages 公開はさらに後続（B3）で扱う。

---

## 1. 固定する骨格と契約（維持すること）

以下の境界契約・アーキテクチャ骨格・DOM 契約は、後続の B2/B3 および将来の再生・離散イベント・動的 Transform 拡張に備えて設計済みである。原則として構造を保ったまま肉付けすること。契約自体の変更が必要と判断した場合は、独自に作り替えず着手前に相談する。

1. **静的ジオメトリと動的フレームの分離（`tools/Studio/web/src/preview-state.ts`, `src/preview.ts`）**
   - `WebGlPreview` は部品（`SceneMesh`）単位で VAO/VBO/IBO を保持し、`geometryCacheKey(scene)` が変わったときのみ GPU バッファを再構築・解放する。全メッシュを CPU 側で 1 本に結合する旧方式へ戻さないこと。
   - 回転・ズーム・左右姿勢変更・速度変更・`on frame` 切り替え・将来の再生フレーム更新は、`setDynamicFrame` / `setViewState` / 同一キーの `setScene` 経由で VBO 再アップロードなしに描画すること。
   - `HandDynamicState.partTransforms` の予約枠は維持する。
2. **縦長プレビューの座標系と回転軸規約（`tools/Studio/web/src/preview-state.ts`）**
   - 初期視点は `DEFAULT_BASE_AZIMUTH_DEG = -50`、水平軸ピッチ `0°`、ローカル Z 回転 `0°`、ズーム `1` とし、左右の柄を下にそろえた縦立ち構図を維持する。
   - 横ドラッグは **左右それぞれのセイバーのローカル Z（長手）軸まわり** に回転（`composeHandRotation`）、縦ドラッグは **画面の水平軸まわり** に回転（`buildViewBasis`、`[-85°, 85°]` 制限）する。
   - 視点空間の法線変換 `normalToUnityView` は `src/surface.rs` および `src/Shaders/Surface.shader` と一致する Unity 視点空間（`+X` 右、`+Y` 上、`+Z` カメラ手前）を維持する。
3. **Engine プロトコルと Surface パッキング契約（`tools/Studio/web/src/protocol.ts`, `src/surface-shader.ts`）**
   - `RenderScene` をはじめとする Engine JSON 型と `formatCameraSetCommand` / `formatPoseSetCommand` / `formatSpeedCommand` / `formatFrameCommand` を使う。
   - `packSurfaceUniforms` が扱う Linear 色空間変換（`srgbByteToLinear`、`applyEmissionLinear`）および `SurfaceUniformPack` の項目を維持する。
   - Node 22 の型ストリップ実行（`node --test`）で直接読み込めるよう、`protocol.ts`、`preview-state.ts`、`surface-shader.ts` は erasable TypeScript 構文と `import type` のみのローカル参照を維持する。
4. **UI 骨格と `data-testid` 契約（`tools/Studio/web/index.html`, `src/preview-controls.ts`）**
   - 縦長プレビューの面積を損なわないヘッダー操作（`preview-reset-view`, `preview-controls-toggle`）、下部クイックバー（`simulation-controls`: `frame-enabled-toggle`, `speed-left-input`, `speed-left-value`, `speed-right-input`, `speed-right-value`）、折りたたみ式姿勢ドロワー（`preview-controls-drawer`, `pose-left-controls`, `pose-right-controls` 各入力とリセット）の `data-testid` を維持する。
   - 折りたたみドロワーは既定で閉じ、初期表示の縦長フレーミングと 390×844 の積み上げレイアウト（横溢れなし）を崩さないこと。

---

## 2. 本実装・検証を委任する範囲

### 2.1 `Surface.shader` 準拠の WebGL2 フラグメントシェーダー実装
- `src/Shaders/Surface.shader`、`src/BeatSaberMod/SaberSurfaceShader.cs`、`src/BeatSaberMod/SaberVisual.cs` に準拠し、`tools/Studio/web/src/surface-shader.ts` の `SURFACE_FRAGMENT_SHADER_SKELETON` を本実装（必要なら `SURFACE_FRAGMENT_SHADER` に整理）へ置き換える。
- 実装対象：
  - `hasSurface == true` の部品：Linear 色空間で `uBaseColorLinear`（`sRGB_to_linear * emission`）を起点とし、UV 縞の解析積分と `fwidth` アンチエイリアス（`StripeColor`）、シード付き 3D 格子ハッシュ・補間による色ノイズ（`SampleNoise`）、解析勾配による法線摂動（`PerturbNormal`）、Unity 視点空間の二灯 MatCap（`AngularLight`）を適用し、出力前に Linear → sRGB へエンコードする。
  - `hasSurface == false` の部品：従来どおり基本照明で描画しつつ、`emission`（`SaberVisual.cs` の `emission != 1` の挙動や視認できる範囲での発色差）を反映する。無効果の部品（`Compact Prism Core` 等）で基本色と左右識別が保たれること。
  - 3D ノイズの位置はセイバーのローカル座標（`vObjectPosition`）、法線摂動はローカル法線（`vObjectNormal`）に適用してから `uNormalToUnityView` で視点空間へ変換し、`Surface.shader` の計算順と一致させること。
- 画面下部の `#renderer-mode` 表示を本実装に合わせて更新する（例：`WebGL2 · Surface` 等）。

### 2.2 キャンバス上のドラッグ回転・ホイールズーム・リセット操作
- `preview-canvas`（または `WebGlPreview` / 操作コントローラー）にポインタドラッグとホイールズームを実装する。
  - 横ドラッグ：`applyDragDelta` を通じて左右それぞれのローカル Z まわりに回転。
  - 縦ドラッグ：画面水平軸まわりに回転。
  - ドラッグ中はポインタキャプチャ（`setPointerCapture`）と `canvas.dataset.dragging = "true"` を設定し、解放・キャンセルで戻す。
  - ホイール：ページやエディターをスクロールさせずに（`preventDefault()`）`applyZoomWheel` で拡大・縮小し、`referenceBounds` による基準フレーミングを維持する。
  - 連続入力は `requestAnimationFrame` 等で不要な重複描画を抑え、スムーズに追従させる。
  - ヘッダーの `Reset` ボタン（およびダブルクリック等の補助操作があれば整合を取って）で `resetView()` を呼び、初期構図へ戻せるようにする。

### 2.3 ライブ操作と Engine 同期の仕上げ
- クイックバーおよびコントロールドロワーからの連続操作（特に速度スライダーの `input` 連打）時に、Engine への問い合わせが詰まったり古い応答で UI が戻ったりしないよう、直列化または最新値コアレッシングを整える。
- `on frame` の ON/OFF、左右速度（0〜12 m/s ほか入力範囲）、左右の表示/非表示・位置・回転・個別リセットが即座にプレビューへ反映され、かつ **静的 VBO の再アップロードが起きない** ことを確認する。
- 内蔵作例の切り替えや別ファイルを開いたとき、Engine 側の姿勢・速度・`frame` 状態と UI 表示・プレビュー視点が整合するようにする。

### 2.4 テスト・WebHarness 拡張・レビュー・文書同期
1. **単体テスト（`npm test`）**：`surface-shader.ts`、`preview-state.ts`、コントロール同期や最新値制御の回帰テストを充実させる。
2. **WebHarness（WSL と Windows ネイティブ Chromium の両方）**：
   - 既存の 34 ゲート（縦長フレーミング・エディター・補完・診断・IME・ドロップ/ダウンロード等）がすべて合格すること。
   - B1 の検証シナリオとゲートを追加する：
     - **表面効果の検証**：Etched Saber で柄の UV 縞・刃/鍔の 3D ノイズと二灯 MatCap が実画面画素に現れること（表面効果のない作例との比較や、効果のある部位の画素分布/コントラスト等で検証）。
     - **回転・ズーム・リセット**：横ドラッグ・縦ドラッグ・ホイールズームで画素が有意に変化し、`Reset` で初期フレームの画素と一致して戻ること。
     - **左右独立の速度連動**：`on frame` を有効化し、左 `0 m/s`・右 `8 m/s` を設定したとき、左と右のリブ周辺で異なる色変化が起きること（`on frame` OFF で元の静止色に戻ること）。
     - **姿勢制御**：ドロワーを開いて片手の非表示・回転変更・リセットが画面に反映され、横溢れがないこと。
   - 成果物（`result.json`、`done.json`、新規 PNG）を `runId` ごとに照合したうえで PNG を目視確認する。
3. **品質チェックと独立レビュー**：
   - `npm run typecheck`、`npm test`、`npm run build`、`wasm32-unknown-unknown` Release ビルド（`-D warnings`）、Rust 側の既存テスト（必要に応じて）を実行する。
   - まとまりごとに独立した新規 Astra（high）によるコードレビューを受け、指摘を解消する。
4. **文書と引き継ぎの更新**：
   - `docs/studio-web.md`、`docs/studio-architecture.md`、`docs/studio-vision.md`、`docs/development-roadmap.md` に B1 で実装された操作・描画仕様を反映する。
   - 完了後、本指示書を `.codex-inbox/対応済み/` へ移動し、`.local-notes/引き継ぎ.md` を更新してコミットする。
