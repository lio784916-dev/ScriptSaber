# 方針書・マイルストン指示書：Studio Web 版の自動検証基盤（WebHarness）・WASM 接続・エディター基盤

## 1. 確定した Web 版 Studio の技術・進行方針

公式 ScriptSaber Studio は、**GitHub Pages 版（共通 Web UI）をリリース時に実用的な状態へ仕上げることを必須目標**とし、Windows ローカル版に先立って GitHub Pages 版を完成させる。共通 Web UI を先に実用化することで、後続の Windows ローカル版は専用ウィンドウ枠・インプロセス IPC・ローカル直接保存・CLI ライブ連携のアダプター追加に集中できる。

Web 版の実装は、検証基盤の確実な立ち上げを最優先し、以下の 2 マイルストンに分けて進める。

- **マイルストン A（今回）：** 実ブラウザ自動検証基盤（WebHarness）の確立 ＋ 素の WASM 接続 ＋ 共通 Web UI 骨格（CodeMirror 6 エディター基盤・内蔵作例・診断/補完・D&D/ダウンロード・最小 WebGL2 疎通）
- **マイルストン B（次回）：** WebGL2 での `Surface.shader` 本格再現・カメラ/左右姿勢/速度・`on frame` ＋ ステップ実行・2D 断面＆制御点ドラッグ・由来ハイライト・旧版表示 ＋ AI コピペ協調・TOML 共有 ＋ GitHub Actions による GitHub Pages 自動デプロイと公開確認

### 1.1 最優先方針：実ブラウザ自動検証基盤（WebHarness）の確立

GUI アプリケーション開発の効率と品質を担保するため、PC 版 `TestHarness` と同じ規律を持つ **Web 版自動検証基盤（WebHarness）** を最初に整備し、以降のすべての実装・レビューサイクルで継続利用する。

- **本番静的成果物の実ブラウザ検証：** ビルド済みの静的配信物（`dist/`＝GitHub Pages にそのまま公開する成果物）を一時ローカルサーバーで配信し、Playwright（ヘッドレス Chromium）で実ブラウザ実行を行う。
- **自己完結と WebGL2 保証：**
  - 実行時は外部ネットワークへのアクセスを遮断または 0 件であることを検証し、外部 CDN や外部フォントに依存しない完全自己完結バンドルを保証する。
  - ヘッドレス環境（WSL / Windows / 将来の GitHub Actions Linux）でも WebGL2 が確実に動作する Chromium 起動設定（ANGLE / SwiftShader フォールバック等）をハーネス側で固定し、WebGL2 コンテキスト取得失敗・シェーダーリンク失敗・`gl.getError() != 0`・真っ黒描画を即不合格とする。
- **製品コードと検証コードの分離：**
  - テスト専用ロジックはハーネス側に閉じ込め、製品 Web UI 側には安定した `data-testid` 属性と、定量照合に必要な最小限の読み取り専用状態属性のみを置く。
  - 検証操作は原則として本物のユーザー入力（クリック、キーボード入力、IME 相当の composition イベント、`DataTransfer` によるドラッグ＆ドロップ、ダウンロードイベント捕捉）で行う。内部関数を直接呼んで UI 操作を省略しない。
- **成果物と「定量合格 → PNG 目視」の規律：**
  - 試行ごとに一意の `runId` を割り当て、`target/web-harness/runs/<runId>/` に `result.json`、各検証画面のスクリーンショット PNG（全体・主要ペイン単体など）、コンソール・ページエラーログを書き出してから `done.json` をアトミックに公開する。
  - ランタイム例外（`pageerror`）、`console.error`、HTTP 失敗、WebGL2 エラー、計測値の欠落、タイムアウトはいずれも不合格とする。
  - 先に `result.json` で全定量ゲートの合格を確認し、合格した当該 `runId` の PNG だけを開いて外観（文字切れ・レイアウト崩れ・コントラスト・描画結果）を目視確認する。

### 1.2 技術選定・依存最小化の方針

長期保守性・軽量さ・第三者による引き継ぎやすさを重視し、Web フロントエンドおよび WASM 接続の依存を最小限に抑える。

1. **WASM と JS/TS の接続は素の `cdylib`（`extern "C"` ＋ 薄い TS グルー）を採用する。**
   - `wasm-bindgen` および `wasm-pack` は使用しない。
   - `studio-engine` はすでに文字列ベースの論理コマンド・JSON・TOML で入出力が完結しているため、PC 版 C ABI と同様の発想で線形メモリ上の UTF-8 バッファ受け渡しによる薄い WASM クレート（`tools/Studio/wasm/`）を作成する。
   - `cargo build --target wasm32-unknown-unknown --release` のみで `.wasm` を生成でき、外部 CLI のバージョン不整合やオフラインビルド阻害を防ぐ。
   - `scriptsaber-core` の外部クレート依存ゼロ、OS / Unity / Beat Saber 非依存の原則は引き続き厳守する。
2. **共通 Web UI は Vite + TypeScript（Vanilla TS / フレームワークなし）+ CodeMirror 6 で構成する。**
   - React / Vue / Svelte などの UI フレームワークは採用せず、標準 DOM API と素の TypeScript で構成する。
   - 実行時バンドルに含める外部依存は CodeMirror 6 の必要最小限パッケージに絞る。開発・検証時の依存は TypeScript、Vite、Playwright を中心に最小限とする。
3. **`StudioHost` 抽象による配布形態の分離を維持する。**
   - Web UI からの論理コマンド実行・シーン取得・ファイル入出力は `StudioHost` インターフェース経由に統一する。
   - Web 版実装（`WasmHost`）は File System Access API などのローカルファイルシステム API を使用せず、ドラッグ＆ドロップ読込とブラウザ経由のダウンロードに統一する。将来の Windows ローカル版（`WindowsHost`）へ UI 変更なしで差し替えられる構造にする。
4. **WebGL2 のポストプロセス（Bloom）は後回しとする。**
   - 3D 描画ではまず `src/Shaders/Surface.shader` 本体の再現を優先し、ポストプロセス Bloom は初回スコープに含めない。
   - 本マイルストン A では WebGL2 コンテキストの初期化、最小メッシュの描画疎通、ピクセル検証ゲートの開通までを行い、`Surface.shader` の本格移植はマイルストン B で実施する。

---

## 2. 今回の自律実装マイルストン（マイルストン A：全 4 まとまり）

以下の 4 つのまとまりを順に実装する。各まとまりごとに Sol（high）が実装し、独立した新規 Astra（high）のレビューおよび指摘解消を経て次へ進むこと。各まとまりの完了・検証後は都度コミットする。

### まとまり 1：`studio-wasm`（素の `cdylib`）とビルド・ホスト接続境界の実装

主な対象：`tools/Studio/Cargo.toml`、`tools/Studio/wasm/`、`docs/studio-architecture.md`（必要に応じて追記）

- `tools/Studio/Cargo.toml` のワークスペースに `wasm` クレート（例：`studio-wasm`）を追加する。既存のデフォルトビルド／テスト（`default-members = [".", "engine"]`）を壊さない構成とする。
- `studio-wasm` は `studio-engine` のみに依存し、`wasm-bindgen` を使わずに `extern "C"` でセッション生成・破棄、線形メモリ確保・解放、論理コマンド実行、現在本文・シーン JSON・診断・補完等の取得を UTF-8 バイト列として受け渡す最小 ABI を提供する。
- 不正なハンドル・不正 UTF-8・コマンドエラー時もパニックで WASM インスタンスを壊さず、構造化されたエラー応答を返す契約にする。
- `crate-type = ["cdylib", "rlib"]` 等を用いてネイティブ環境での単体テストを実装し、内蔵作例読込・`replace-text`・`diagnostics`・`complete`・`undo` / `redo`・`scene`・エラー復帰を検証する。
- `wasm32-unknown-unknown` ターゲットでの Release ビルドを `-D warnings` で通し、生成された `.wasm` バイナリが `wasm-bindgen` なしで動作するエクスポート構成になっていることを確認する。

### まとまり 2：WebHarness（Playwright 自動検証 CLI）の確立と最小 Web UI 骨格・WebGL2 疎通

主な対象：Web UI ディレクトリ（例：`tools/Studio/web/`）、WebHarness ディレクトリ（例：`tools/WebHarness/` または `tools/Studio/web/harness/`）、`.gitignore`

- 製品 Web UI と WebHarness のディレクトリ境界を明確にし、`node_modules/` や Web ビルド出力（`dist/`）が Git に誤って追跡されないよう `.gitignore` を整備する。
- **最小 Web UI 骨格**を Vite + TypeScript（Vanilla TS）で作成する：
  - `StudioHost` インターフェースと `WasmHost`（`studio-wasm` の `.wasm` 読み込み＋薄い TS グルー）を実装。
  - 明確なペイン骨格（ツールバー、エディター領域、3D WebGL2 キャンバス領域、診断・ステータス領域）を配置し、安定した `data-testid` を付与。
  - WebGL2 キャンバスで `studio-engine` の `render_scene`（または内蔵作例の先頭メッシュ）を受け取り、最小の単色／基本色シェーダー＋深度テストで実際に立体を描画して疎通する。
- **WebHarness CLI** を Playwright（ヘッドレス Chromium）で実装する：
  - 1 コマンドでビルド済み `dist/` を一時ローカルサーバー配信し、固定ビューポート（例：1440×900、`deviceScaleFactor: 1`）・外部ネットワーク遮断・WebGL2 有効化設定で Chromium を起動する。
  - 試行ごとに `runId` を発行し、`target/web-harness/runs/<runId>/` に `result.json`、全体 PNG、3D キャンバス単体 PNG、ログを出力し、最後に `done.json` をアトミック公開する。
  - 定量ゲートとして最低限以下を実装・検証する：
    1. `pageerror` = 0、`console.error` = 0、外部／失敗 HTTP リクエスト = 0
    2. WASM ロード成功および内蔵作例一覧取得成功
    3. 主要ペインのレイアウト健全性（ビューポート内収まり、サイズ > 0、重なり・意図しない横溢れなし）
    4. WebGL2 コンテキスト取得成功、`gl.getError() === 0`、シェーダーリンク成功、3D キャンバスに背景色以外の描画ピクセルが存在すること（真っ黒／未描画の検出）
- この段階で実際に WebHarness を実行し、全定量ゲート合格を確認したうえで生成 PNG を目視検証する（実ブラウザ自動検証ループの開通確認）。

### まとまり 3：CodeMirror 6 エディター基盤とファイル入出力・WebHarness シナリオ拡充

主な対象：共通 Web UI、WebHarness シナリオテスト

- 最小骨格のエディター領域に **CodeMirror 6** を組み込み、`studio-engine` と完全に同期させる：
  - UTF-8 バイト範囲（Engine）と UTF-16 文字位置（CodeMirror）の正確な相互変換（マルチバイト文字・コメント・CRLF/LF・BOM を含むケースの単体テスト付き）。
  - **内蔵公式作例 8 点の切り替え UI：** 起動時に公式作例（Etched Saber 等）を開いた状態にし、一覧から切り替えて即編集・確認できる。
  - **書きかけ対応の診断・波線・補完・引数ヒント：**
    - `diagnostics` 結果をエディター内の波線および診断パネルに表示（複数診断・行/列・メッセージ・クリックで該当箇所へジャンプ）。
    - `complete` 結果を CodeMirror の補完ポップアップおよび引数ヒントとして表示。Etched Saber 編集中に `section.` で `extrude`、`.material(` で `etchedSteel` 等が候補に出て選択確定できること。
    - コメント行（`// let ...`）後の後続宣言の継続解析・独立診断が UI 上でも崩れないこと。
  - **Engine 主導の Undo / Redo と IME 対応：**
    - タイピング編集を Engine の `replace-text` と履歴へ統合し、Undo / Redo（ツールバーおよびキーボードショートカット）で本文と 3D プレビューが同期して戻ること。
    - 日本語 IME の変換中（`compositionstart` 〜 `compositionend`）に途中文字で Engine 履歴を汚さず、確定時にまとめて取り込むこと。
  - **ファイル入出力（Web 版仕様）：**
    - `.scriptsaber` ファイルのドラッグ＆ドロップ読み込み（ドロップ対象表示＋不正ファイル時のエラー通知）。
    - 現在の本文を `.scriptsaber` ファイルとしてブラウザダウンロード保存（File System Access API は使用しない）。
  - **最小 3D プレビューのリアルタイム連動：** 本文編集・作例切替・Undo/Redo に連動して最小 WebGL2 3D プレビューが再描画され、エラーで現在版が評価できないときもクラッシュせず状態表示できること。
- **WebHarness に以下の実ブラウザ E2E 定量ゲートを追加し、全合格させる：**
  - 内蔵作例切替（`green-prism` ↔ `etched-saber` 等）と 3D キャンバス実ピクセル変化の検証。
  - Etched Saber での書きかけ入力（`section.` / `.material(`）→ 補完ポップアップの実 DOM 出現 → 選択確定による本文反映。
  - 書きかけエラー時の複数診断パネル表示・波線表示・修正後の診断 0 件復帰。
  - 編集 → 1 回の Undo → Redo での本文一致および IME 相当の composition イベント入力の安全処理。
  - `.scriptsaber` の模擬ドラッグ＆ドロップ読込と、ダウンロードボタンによるファイル取得・内容バイト一致。

### まとまり 4：ドキュメント同期・総合検証・引き継ぎ

主な対象：`docs/studio-architecture.md`、`docs/studio-vision.md`、`docs/development-roadmap.md`、`docs/studio-web.md`（または Web UI / WebHarness のビルド・検証手順文書）、`.local-notes/引き継ぎ.md`

- Web UI のディレクトリ構成・WASM 接続仕様・WebHarness CLI の実行手順と定量ゲートの読み方をドキュメントへ反映し、既存設計文書と同期する。
- 以下をすべて通して総合検証する：
  - `studio-wasm` の `wasm32-unknown-unknown` Release ビルド（`-D warnings`）およびホスト単体テスト
  - 共通 Web UI の型チェック・単体テスト（UTF-8/UTF-16 変換・`StudioHost` 契約等）・本番 `dist/` ビルド
  - WebHarness CLI の全シナリオ実行（`result.json` 全ゲート合格、`done.json` 照合、合格 `runId` の PNG 目視確認）
  - 既存回帰：`scriptsaber-core`（Linux Debug/Release・Windows Release）、`tools/Studio` CLI（Linux・Windows）、`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo doc`、`tests/InteropSmoke`
  - （`scriptsaber-core` または PC Mod に変更が生じた場合は、PC 版 Beat Saber 1.40.8 FPFC Solo TestHarness の回帰検証も実施する）
- `.local-notes/引き継ぎ.md` にビルド手順・WebHarness 実行結果（`runId`・ゲート件数・PNG パス・所要時間）・次段階（マイルストン B）の再開点を記録し、本指示書を `.codex-inbox/対応済み/` へ移す。

---

## 3. スコープ外（本マイルストンで手を付けないこと）

以下はマイルストン B 以降の対象とし、本マイルストンでは実装しない。

- WebGL2 での `src/Shaders/Surface.shader` 本格移植（UV 縞・3D ノイズ・法線摂動・二灯 MatCap）、マウスカメラ操作、左右姿勢・速度スライダー、`on frame` 連動 UI（マイルストン B）。
- ポストプロセス Bloom（さらに後続）。
- ステップ実行 UI、2D 断面 Canvas、ベジェ制御点ドラッグ操作、コード⇔形状の双方向由来ハイライト、旧版プレビュー表示 UI（マイルストン B）。
- AI 相談用テキストのコピー／ダウンロード、TOML エクスポート／インポート、AI 回答（本文／コマンド列）貼り付け UI（マイルストン B）。
- GitHub Actions ワークフローによる GitHub Pages 本番自動公開（マイルストン B）。
- Windows ローカル版専用ウィンドウ exe（WebView2 / Tauri 等）とライブ CLI 連携。
- `scriptsaber-core`への外部クレート追加、`wasm-bindgen` / `wasm-pack` 導入、React 等の UI フレームワーク導入、File System Access API の利用。

---

## 4. 完了条件・途中停止条件

### 完了条件

1. まとまり 1〜4 が完了し、各まとまりで独立した Astra（high）のレビューと指摘解消を通過していること。
2. `studio-wasm` が `wasm-bindgen` なしで `wasm32-unknown-unknown` Release ビルド（`-D warnings`）に合格し、ネイティブ単体テストも合格していること。
3. 共通 Web UI が Vanilla TypeScript + Vite + CodeMirror 6（UI フレームワーク依存ゼロ）で本番 `dist/` ビルドできること。
4. WebHarness CLI が本番 `dist/` を一時ローカル配信し、ヘッドレス Chromium 上で全シナリオの定量ゲート（ランタイム健全性・外部通信ゼロ・レイアウト健全性・WebGL2 非真っ黒描画・補完/診断/Undo/IME/D&D/ダウンロード）に合格し、`done.json` 照合後に合格 PNG を目視確認していること。
5. 既存の Rust コア・Studio CLI・InteropSmoke の全回帰検証に合格していること（コアや Mod に変更があれば PC 版 FPFC Solo TestHarness も合格）。
6. 完了後、本指示書を `.codex-inbox/対応済み/` へ移し、`.local-notes/引き継ぎ.md` を更新してコミット・停止すること。

### 途中停止条件

- ネットワーク制限や環境制約により、必要な npm パッケージ（Vite / TypeScript / CodeMirror 6 / Playwright）やヘッドレス Chromium バイナリを取得・実行できない場合（回避・モックで済ませず、不足項目とエラー内容を報告して停止する）。
- `scriptsaber-core` の外部依存ゼロ、PC Mod 向け C ABI 互換性、または既存 Studio CLI 互換性を維持できない設計衝突が生じた場合。
- 同じテスト項目、同じ WebHarness ゲート、または同じ起動段階で 3 回連続して失敗した場合。
- 利用枠の所定下限に達した場合（その時点の区切りまで整理し、引き継ぎメモを更新して停止する）。
