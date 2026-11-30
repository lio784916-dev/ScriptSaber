# マイルストン B3：AI 相談・貼り付け・TOML 共有 UI と GitHub Pages 公開の仕上げ・検証

Studio Web 版のマイルストン B3（AI 相談用プロンプト生成とコピー／保存、AI 回答の貼り付け適用、セッション TOML の書き出し／貼り付け・ドロップ復元、GitHub Pages デプロイワークフロー）の本体実装・契約単体テスト（Rust Studio workspace 81/81、Web 単体 30/30）・既存 WebHarness（63/63）は直近のコミットで組み込み済みである。

今回は **実装済みの骨格と契約を維持したまま、エッジケースの点検仕上げ・B3 WebHarness シナリオの追加・両環境総合検証・独立 Astra レビュー・文書同期** を実施して、Studio Web 実用版（マイルストン B）を完了させる。

---

## 1. 実装済みであり維持すること（固定する骨格・契約）

1. **Engine / WASM / Host 契約**
   - `tools/Studio/engine/src/session.rs`：`Session::status()` が返す `canUndo` / `canRedo`
   - `tools/Studio/wasm/src/lib.rs`：`studio_session_restore_v1(toml: u32) -> u32`
   - `tools/Studio/web/src/host.ts`：`StudioHost.restoreSession(toml: string): Promise<void>`（復元失敗時は既存セッションを維持する契約）
   - `tools/Studio/web/src/protocol.ts`：`formatPasteSourceCommand`、`formatPasteCommandsCommand`、`PasteCommandsResponse`
2. **指示先行型 AI プロンプト生成と貼り付け整形（`tools/Studio/web/src/sharing-format.ts`）**
   - `buildAiPrompt`：AI にそのまま渡して `scriptsaber` 単一コードブロック全文または論理コマンド列を返させるための指示ヘッダー・現行 DSL ルール・Engine `ai-context` 結合形式を維持する（実チャット AI での実地テストを別途行うため、出力構造を崩さないこと）。
   - `extractPastedCommands`、`isSessionTomlFile`、`defaultExportFilename`
   - Node 22 の型ストリップ実行（`node --test`）を維持するため、erasable TypeScript 構文と `import type` のみのローカル参照を保つこと。
3. **共有モーダルと `data-testid` 契約（`tools/Studio/web/index.html`, `src/sharing-panel.ts`）**
   - ツールバー：`open-share`
   - ダイアログとタブ：`share-dialog`、`share-close`、`share-tabs`、`share-tab-ai`、`share-tab-paste`、`share-tab-toml`、`share-notice`
   - AI タブ：`share-panel-ai`、`ai-request-input`、`ai-reply-format`、`ai-prompt-output`、`copy-ai-prompt`、`download-ai-prompt`、`refresh-ai-prompt`
   - 貼り付けタブ：`share-panel-paste`、`paste-mode`、`paste-input`、`apply-paste`、`clear-paste`
   - TOML タブ：`share-panel-toml`、`toml-export-output`、`copy-toml`、`download-toml`、`toml-restore-input`、`restore-toml`
4. **GitHub Pages ワークフロー（`.github/workflows/deploy-studio-pages.yml`）**
   - `main` への push（関連パス変更時）と `workflow_dispatch` の両トリガーで `tools/Studio/web/dist/` を Pages へ公開する構成を維持する。
5. **今回やらないこと（非対象）**
   - Bloom シェーダー
   - Windows ローカル専用ウィンドウとライブ CLI IPC（Web 版実用化・公開後の次フェーズ）
   - GitHub リモートへの `git push` や GitHub リポジトリ設定（Pages Source = GitHub Actions）の変更（ローカルコミットまでとし、push と公開設定はユーザー側で行う）

---

## 2. Codex に委任する仕上げ・検証範囲

### 2.1 境界ケースの点検と仕上げ修正
実装済みコード（`sharing-panel.ts`、`sharing-format.ts`、`main.ts`、`editor.ts`、`host.ts`、`style.css`）を点検し、不備や取りこぼしがあれば修正する。特に以下を重点確認すること：
- **AI 相談プロンプトの生成・コピー・ダウンロード**：
  - 依頼入力欄と返答形式（`source` / `commands`）の切替がリアルタイムにプレビューへ反映されること。
  - `Copy AI prompt` / `Download .md` が動作し、クリップボード API 失敗時にも明確なエラー案内が出ること。
  - モーダルを閉じて再度開いたとき、最新のソース・診断・停止位置・版番号でプロンプトが再生成されること。
- **貼り付け適用（`paste-source` / `paste-commands`）と 1 回 Undo**：
  - Markdown の ```` ```scriptsaber ```` コードブロック付き本文を `Apply to Studio` で適用でき、1 回の Undo で元の本文とプレビューに戻り、1 回の Redo で再適用できること。
  - 複数候補コードブロック等の不正入力では本文を変更せず、モーダル内に明確なエラーを出して入力欄の内容を保持すること。
  - 論理コマンド列（素のテキスト、または単一コードブロック囲み）の適用で、複数編集が 1 回の Undo にまとまること。途中行でエラーが出た場合も、適用済み前半がエディター・プレビュー・Undo ボタンへ正確に同期され、失敗行番号がモーダルに表示されること。
- **セッション TOML 共有・復元（貼り付け＆`.toml` ドロップ）**：
  - 停止位置（例：停止 13 や旧版表示状態）・左右速度・`on frame`・姿勢を変更した状態で TOML を書き出し、別作例へ切り替えたあと貼り付けまたは `.toml` ファイルドロップで復元したとき、元の `.scriptsaber` ファイルなしで本文・停止位置・旧版状態・表示設定が完全復元されること。
  - 不正な TOML や不正な UTF-8 の `.toml` ドロップではエラーを表示し、既存の作業中ドキュメントとプレビューが保たれること。
  - モバイル幅（390×844）でもツールバーとモーダルに横溢れがないこと。

### 2.2 WebHarness B3 シナリオ追加と総合検証
既存の 63 ゲートをすべて維持したまま、WebHarness に B3 の中核不変条件を検証する簡潔で重複のないシナリオ（例：`b3-sharing-scenarios.mjs`）を追加する：
1. **AI 相談プロンプト**：モーダルを開き、依頼文入力・`source`/`commands` 切替・ダウンロード（`.md`）および生成内容（指示ヘッダー・DSL ルール・ソース・診断・TOML）を検証。
2. **貼り付け適用と 1 回 Undo**：Markdown ```` ```scriptsaber ```` ブロック付き回答の適用 → 本文・3D 画素変化 → 1 回 Undo で元本文・元画素へ復帰。および論理コマンド列（コードフェンス付き含む）の適用と部分失敗時のエラー表示・同期を検証。
3. **セッション TOML 書き出し・復元**：編集済み＋停止 13＋速度/フレーム変更のセッションを TOML ダウンロード → 別作例へ切替 → 貼り付け復元および `.toml` ドロップ復元で本文・停止位置・速度・3D 画素が一致すること、不正 TOML で既存状態が壊れないことを検証。

検証コマンド：
- `tools/Studio`：Rust ワークスペーステスト（Linux / Windows x64）、`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`wasm32-unknown-unknown` Release ビルド（`-D warnings`）
- `tools/Studio/web`：`npm run typecheck`、`npm test`、`npm run build`
- WebHarness：**WSL Chromium** および **Windows ネイティブ Chromium** の両方で全ゲート合格し、`runId` ごとに `result.json`、`done.json`、`harness.log`、ファイル一覧を照合したうえで新規・主要 PNG を目視確認する。

### 2.3 独立レビュー・文書同期・締め作業
1. 独立した新規 **Astra（high）** に B3 全体の差分（Rust・WASM・Web・ワークフロー・テスト・ハーネス・不要コードの有無）をレビューさせ、指摘を解消して承認を得る。
2. 以下の文書を B3 完了（Studio Web 実用版完成・GitHub Pages 公開ワークフロー整備）の状態へ同期する：
   - `docs/studio-web.md`（AI 相談・貼り付け・TOML 共有・GitHub Pages 公開手順と URL を追記）
   - `docs/studio-architecture.md`（`studio_session_restore_v1`、`canUndo`/`canRedo`、共有 UI の記述を同期）
   - `docs/studio-vision.md`、`docs/development-roadmap.md`、`README.md`（Web 版完成の現状とロードマップチェック項目を更新）
3. 変更をコミットし、本指示書を `.codex-inbox/対応済み/` へ移し、`.local-notes/引き継ぎ.md` を更新する。
