# 独立して進められる開発トラック指示書（Bloom・再現契約文書・Windows ローカル版 C1/C2）

## 目的と全体方針

Studio Web の手動テスト（UI 感触・実チャット AI 往復・GitHub Pages 初回公開）とは独立して進められる実装・文書化を、手戻りのない範囲で段階的に完遂する。

今回は長時間にわたって自律的に作業を進める前提のため、**以下の 4 トラックを必ず記載順に実行し、トラックごとに「実装 → 全検証 → 独立 Astra（high）レビュー → コミット → `.local-notes/引き継ぎ.md` 更新」を完結させてから次へ進むこと。**

1. **Track 1**: Studio Web 3D プレビューの Bloom（発光のにじみ）対応
2. **Track 2**: 描画・形状の再現契約文書と公開構成表（README / ロードマップ）の整備
3. **Track 3**: Windows ローカル版 Studio C1（単体 exe 専用ウィンドウ + ネイティブ Engine インプロセス IPC + 直接ファイル開閉・上書き保存）
4. **Track 4**: Windows ローカル版 Studio C2（名前付きパイプによるローカル CLI ライブ操作）

---

## 長時間作業の安全弁（厳守）

- **設計の勝手な拡張を禁止する。** 本指示書の「今回は触らない非対象」に該当する領域は変更しない。
- **代替回避策を禁止する。** 特に Track 3 / 4 でローカル HTTP / WebSocket サーバーを立ち上げたり、外部ブラウザータブを開いたりする回避策は禁止する。
- **ブロッカー時のクリーン停止。** Track 3 の事前確認でオフライン Cargo キャッシュ不足や WebView2 環境不足などにより設計どおりの実装が不可能な場合、または同一テスト／起動段階で 3 回連続失敗した場合は、無理に進めず、**完了済みトラックまでをクリーンにコミットした状態で停止**し、原因・試行記録・不足前提を `.local-notes/引き継ぎ.md` に残して報告すること。
- **完了時の受け箱運用。** Track 1〜4 をすべて完了した場合のみ、本ファイルを `.codex-inbox/対応済み/` へ移動する。途中トラックで停止した場合は本ファイルを `.codex-inbox/` に残し、完了済みトラックと残トラックを `.local-notes/引き継ぎ.md` に明記する。

---

## Track 1: Studio Web 3D プレビューの Bloom（発光のにじみ）対応

### ゴール
WebGL2 プレビューに PC Mod 準拠の発光にじみ（Bloom）ポストプロセスを追加し、`playerColor` 部品の周囲にグローが描画され、固定色部品および `on frame` 更新部品では面の色が崩れず周囲へにじまないことを定量検証する。

### 固定契約・仕様
1. **PC Mod の Bloom アルファ規則に厳密一致させる**（参照：`src/BeatSaberMod/SaberVisual.cs` の `ApplyEmission` および `UpdateFrameColors`）。
   - `SceneMesh` が既に持つ `baseColorSource`、`frameColorSrgb`、`emission` をそのまま使用する（`studio-engine` のプロトコル破壊変更は不要）。
   - `bloomAlpha = (mesh.frameColorSrgb === null && mesh.baseColorSource === "playerColor") ? clamp(mesh.emission, 0, 1) : 0`
   - 固定色（`fixedSrgb`）および `on frame` で色が更新された部品は `bloomAlpha = 0` とし、Bloom バッファへ寄与させない（不透明な面色とエッジを保つ）。
2. **WebGL2 ポストプロセス構成（スリム維持）**
   - オフスクリーンカラー＋深度バッファ（浮動小数点レンダーターゲットが使える場合は `RGBA16F`、非対応環境でも `RGBA8` フォールバックで動作すること）にシーンを描画し、フレームバッファのアルファまたは独立アタッチメントで Bloom 寄与分（`rgb * bloomAlpha`）を抽出する。
   - ハーフ／クォーター解像度での分離ガウスぼかし（横パス・縦パス）を行い、最終合成パスで線形色空間にて元シーンへ加算合成してから sRGB 変換してキャンバスへ出力する。
   - リサイズ・コンテキスト損失・破棄（`dispose`）時にすべての FBO / Texture / Program / VAO を確実に解放する。
3. **既存不変条件の維持**
   - 視点ドラッグ、ズーム、左右の姿勢・速度、`on frame` 切替時の **頂点／インデックスバッファ再転送回数 0** を維持する。
   - **Web UI のレイアウト・操作項目は変更しない。** Bloom のオン／オフ切替ボタン等は追加しない（PC Mod 準拠の常時適用）。
   - 既存の色空間・発光計算は `tools/Studio/web/src/surface-shader.ts` の単一経路に集約し、重複計算を作らない。

### 受け入れ条件・検証
- `tools/Studio/web` の型検査、Node 単体テスト（Bloom アルファ判定・フォールバック条件を含む）、Vite 本番ビルドが合格すること。
- WebHarness（WSL Chromium および Windows ネイティブ Chromium の両方）に、以下の最小シナリオを追加して全件合格すること（既存 69 項目も回帰合格）：
  - `compact-prism-core`（`playerColor`・`emission = 1`）で、刃シルエットのすぐ外側の背景画素に明確な発光にじみ（背景基準色からの RGB 増加）が定量観測されること。
  - `green-prism`（固定色 `#40C080`・`emission = 1.5`）および `etched-saber`（固定色／`on frame` 色更新）で、刃シルエット外側の背景画素に Bloom 漏れがないこと（背景差 0 または許容丸め誤差以内）。
  - 既存のバッファ再転送 0・外部通信 0・WebGL エラー 0・コンソールエラー 0 を維持し、新規 PNG を目視確認すること。

---

## Track 2: 公開・再現向けドキュメント整備

### ゴール
第三者や将来の別レンダラーが現行の形状・表面・色・発光を再現できる契約文書を整備し、README に公開製品と開発ツールの構成表を追加する。

### 作業内容
1. **描画・形状の再現契約文書 `docs/rendering-contract.md` を新設する**
   - 必ず現行実装（`src/` 配下の形状生成・材質・表面設定、`src/Shaders/Surface.shader`、`src/BeatSaberMod/SaberVisual.cs`、`tools/Studio/web/src/surface-shader.ts`・`preview.ts` 等）と 1 項目ずつ照合し、実装と 100% 一致する事実のみを簡潔に記述する（推測・未実装仕様は書かない）。
   - 必須記載項目：
     - 座標系（XY 断面、+Z が刃先、単位 m、メッシュ表面の巻き順）
     - 形状生成の既定値と上限（三次ベジェの分割数、1 断面の最大サンプル点数、同時存在メッシュ上限・頂点上限、`box` / `cylinder` / `extrude` の配置基準と各面の UV 展開規則）
     - 色空間と発光規則（sRGB ↔ Linear 変換式、`emission` の適用範囲と乗算規則、固定色 vs `playerColor` vs `on frame` 色更新における Bloom アルファ規則）
     - 表面シェーダー規則（UV 縞の画素幅積分、シード付き 3D 格子ノイズのハッシュ・補間、法線摂動、視点空間変換と二灯 MatCap の角度・傾き・減衰計算）
     - PC Mod・Studio WebGL2・Studio CLI CPU レンダラーの再現範囲対応表
2. **既存ドキュメントからの相互リンクと構成表の反映**
   - `README.md` に「公開製品・再利用部品」と「開発・検証・ビルド補助ツール」を区別する構成表を追加する（`docs/development-roadmap.md` の区分に一致させる）。
   - `docs/development-roadmap.md`、`docs/pc-mod.md`、`docs/studio-architecture.md` から `docs/rendering-contract.md` へ適切にリンクする。
   - `docs/development-roadmap.md` の「開発の節目で確認すること」を現行実装・検証結果と照合し、確実に達成済みの項目のみ `[x]` に更新する（未実施の項目は `[ ]` のまま残す）。

### 受け入れ条件・検証
- 文書内のすべての数値・式・ファイルパス・リンク先が現行リポジトリと一致すること。
- 独立 Astra（high）レビューで実装との乖離・リンク切れがないことを確認し、コミットする。

---

## Track 3: Windows ローカル版 Studio C1（専用ウィンドウ + インプロセス IPC + 直接開閉・上書き保存）

### 事前確認ゲート（着手前に必須）
実装に入る前に、以下をコマンドで確認し、結果を記録すること：
1. Windows 側で WebView2 Runtime が利用可能か（レジストリまたはシステム配置の確認）。
2. Rust のビルド環境で Windows 専用ウィンドウに必要なクレートが利用可能か（まずオフラインキャッシュを確認し、不足する場合は Cargo が取得できるかを確認）。
- **停止条件**: ネットワーク制限や環境制約で WebView2 バインディング等の必須クレートが取得できず、ローカル HTTP サーバーなしでの単体 exe 専用ウィンドウ構築が不可能な場合は、回避策を取らずここで停止し、不足クレートと確認結果を `.local-notes/引き継ぎ.md` に記録すること。

### 固定アーキテクチャ契約（厳守）
1. **単体 exe・ゼロサーバー原則**
   - ローカル HTTP サーバー、WebSocket サーバー、外部ブラウザータブは一切使用しない。
   - `tools/Studio/web/dist/` の静的アセット（HTML / JS / CSS。ネイティブ版では WASM は読み込まないか、読み込み経路を `NativeHost` に切り替える）を Windows 実行ファイルに埋め込み、WebView2 のインプロセス応答（カスタムリソースハンドラー等）で提供する。
   - 外部ネットワーク通信はゼロとする（外部 URL へのナビゲーションや外部リクエストを遮断）。
2. **スリムなクレート構成**
   - `tools/Studio/desktop/` として独立したワークスペースメンバー（または Windows 専用バイナリクレート）に分離する。
   - `tools/Studio/Cargo.toml` の `default-members` は既存の CLI と Engine を維持し、`studio-wasm` および `scriptsaber-core` に一切の OS 依存・外部依存を追加しない。
   - 重いフレームワーク（Tauri フルテンプレートや多数のプラグイン群）は導入しない。最小限の Rust + WebView2 構成（`windows-sys` / `wry` 等、依存が最小で単体 exe 化しやすい構成）を選ぶ。
3. **`StudioHost` 契約の共通利用**
   - 共通 Web UI 側（`tools/Studio/web/src/host.ts` および初期化箇所）に、WebView2 環境検出時に選択される `NativeHost`（`StudioHost` 実装）を追加する。
   - Web ブラウザー環境では従来どおり `WasmHost` が使われ、GitHub Pages 向け静的 `dist/` の振る舞いを一切変えない。
   - UI から ネイティブ `studio-engine::Session` への論理コマンド実行はインプロセス IPC（例：`window.chrome.webview.postMessage` による JSON-RPC 風の要求／応答、リクエスト ID 付き直列・非同期解決）で完結させる。
4. **ローカルファイルの直接読み込み・上書き保存**
   - コマンドライン引数で `.scriptsaber` パスを指定して起動した場合、そのファイルを直接開いた状態で起動する（未指定時は内蔵 `etched-saber`）。
   - `NativeHost.openFile`（ドロップまたは OS 標準ファイル選択ダイアログ）および `NativeHost.saveFile`（開いているローカルファイルへの直接上書き保存、内蔵作例などパス未確定時は OS 標準の「名前を付けて保存」ダイアログ）を実装する。
   - 保存は一時ファイル書き込み＋置換（または原子的書き込み）で破損を防ぎ、成功時は Engine 側の保存済み状態（`saved`）を更新して `Modified` 表示が消えるようにする。
   - `.toml` ドロップや `Session TOML` の復元・書き出しも `NativeHost` 経由で動作すること。
   - 既存の Web UI 側の操作（保存ボタン等）は最小の接点変更に留め、Web UI のレイアウト構造やスタイルは変えない。

### 受け入れ条件・検証
- Windows x64 Release で単体 exe（例：`scriptsaber-studio-desktop.exe`）が警告 0（`-D warnings`）でビルドできること。
- 自動検証（単体テスト + Windows 統合テスト）で以下を確認すること：
  - インプロセス IPC ブリッジによる論理コマンド往復（`status` / `show` / `replace-text` / `scene` / `undo` / `redo` / `dump` / `restore`）、不正入力のエラー返却、セッション状態維持。
  - ローカル `.scriptsaber` を開いて編集 → 直接上書き保存 → ディスク上のファイルバイト列と UTF-8 / 改行の一致、`dirty == false` への遷移。
  - 実際の専用ウィンドウ起動テスト（自動終了フラグまたはテストハーネスフックにより、WebView2 初期化完了・初回シーン描画完了・IPC 応答・外部通信 0・正常終了コード 0 を検証し、ハングしないこと）。
- 既存回帰確認：Rust コアテスト、Studio workspace テスト、`studio-wasm` Release ビルド、Web 型検査・単体テスト・Vite ビルド、WebHarness（WSL・Windows 両方）がすべて合格すること。
- 使い方・ビルド手順を `docs/studio-architecture.md` または新設の最小セクション（`docs/studio-web.md` / `docs/studio-desktop.md`）に簡潔に記録する。

---

## Track 4: Windows ローカル版 Studio C2（名前付きパイプによるローカル CLI ライブ操作）

※ Track 3 が全検証および独立 Astra（high）レビューに合格し、コミット完了した場合のみ着手する。

### ゴール
起動中の Windows ローカル版 Studio のセッションに対し、ローカル CLI（`scriptsaber-studio`）から名前付きパイプ経由で論理コマンドを送信でき、結果が専用ウィンドウの UI（エディター・3D/2D プレビュー・ステップ・履歴ボタン）にリアルタイム反映されること。

### 固定契約・仕様
1. **安全な名前付きパイプ設計**
   - Windows ローカル版 Studio 起動時に、現在ユーザーのみアクセス可能な DACL（他ユーザーからの接続拒否）を設定した名前付きパイプ（例：`\\.\pipe\scriptsaber-studio-<pid>`、および任意指定 `--pipe <name>`）を開く。
   - ローカル HTTP / WebSocket ポートは一切開かない。
   - 終了時はパイプを確実に閉じ、バックグラウンドスレッドをリークさせない。
2. **単一セッションの直列排他と UI 同期**
   - ウィンドウ UI からの IPC 要求と、名前付きパイプ経由の CLI コマンドは、同一の `studio-engine::Session` に対して厳密に直列実行する。
   - CLI 側からのコマンドで本文・カーソル・停止位置・カメラ・左右姿勢／速度・フレーム設定・セッション復元が変化した場合、ネイティブホストから WebView2 側へ状態更新通知イベントをプッシュし、Web UI が即座に再同期（エディター本文・診断・3D/2D 描画・Undo/Redo 可否の更新）を行う。
   - UI 側がドラッグ中・IME 変換中・保留入力中であっても、既存の排他・世代照合規則に沿って安全に同期し、クラッシュやデータ破損を起こさないこと。
3. **CLI 側の最小サブコマンド**
   - `scriptsaber-studio` にライブ接続用の最小コマンド（例：`scriptsaber-studio live --pipe <name> <command...>` または標準入力から 1 行 1 コマンド実行）を追加し、Engine の応答（テキスト／JSON／エラー）と終了コードをそのまま返す。
   - 従来の単体 CLI（`open` / `restore` / `example`）の挙動は壊さない。

### 受け入れ条件・検証
- Windows 統合テストで以下のエンドツーエンドを自動検証すること：
  1. 専用ウィンドウを起動（テスト用パイプ名と一時 `.scriptsaber` を指定）。
  2. 別プロセスの `scriptsaber-studio` CLI から名前付きパイプ経由で `status`、`replace-text`、`speed right 8`、`step` 等を実行。
  3. ウィンドウ側 UI が変更を受信して再描画・版番号更新されたことを観測（テストフックまたは状態照会）。
  4. ウィンドウ経由または CLI 経由で保存したファイルに期待どおりの変更が反映されていること。
  5. 不正コマンド送信・クライアント強制切断後もウィンドウが正常稼働し続け、最後に終了コード 0 でクリーン終了すること。
- Rust コア・Studio workspace・desktop・WASM・WebHarness すべての回帰検証および独立 Astra（high）レビューに合格し、コミットすること。

---

## 今回削除・一本化する対象 / 今回は触らない非対象

### 削除・一本化する対象
- Track 1 で色空間・発光・Bloom アルファの計算が重複する場合、`surface-shader.ts` の単一関数に一本化し、旧重複計算を残さない。
- Track 3 / 4 の実装途中で生じた仮プロトコル・未使用のフォールバック分岐・重複テストシナリオは、同じコミット内で削除する。

### 今回は触らない非対象
- Studio Web の UI レイアウト変更、`style.css` / `main.ts` の大規模リファクタリング
- AI 相談プロンプトの文面・返答抽出仕様の変更
- PC 版 Beat Saber Mod のゲーム内セイバー選択 UI、および DSL 正式文法・`param`・トレイル詳細構文の追加
- GitHub への `git push`、GitHub Pages 設定変更
- 資材対応の先行実装、WebGPU、外部 LSP、他プラットフォーム対応
