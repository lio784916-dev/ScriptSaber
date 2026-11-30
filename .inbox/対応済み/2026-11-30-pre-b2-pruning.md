# マイルストン B2 着手前の剪定（コード・形式の一本化）

マイルストン B2 の機能実装に入る前に、未リリース段階の旧互換分岐・未使用 ABI・廃止済み PoC 資産を削除し、コードベースをスリムに一本化する。**この作業では新機能を追加しない。**

以下に削除・一本化の対象と非対象を確定しているため、方針確認は不要。対象に沿って迷わず整理すること。

---

## 1. 今回削除・一本化する対象

### 1.1 旧 C# PoC と旧 PoC 作例の完全削除
- 以下の 6 ファイルを削除する：
  - `src/Geometry/BladeMesh.cs`
  - `src/Language/SaberDefinition.cs`
  - `src/Language/SaberFileReader.cs`
  - `src/Language/SaberParser.cs`
  - `docs/poc.md`
  - `examples/compact-prism.scriptsaber`（廃止済みの旧 PoC 記法 `saber "Compact Prism" version 0.1` のため）
- `tools/Studio/engine/src/session/examples.rs` の `builtin_examples()` から `"compact-prism"` を取り除き、現行構文で有効な 7 作例に整理する。
- 内蔵作例数（8 件 → 7 件）と旧 PoC 削除に合わせて、以下を同期する：
  - `tools/Studio/web/harness/baseline.mjs`（`exampleIds`）
  - `tools/Studio/web/tests/host.test.mjs`
  - `tools/Studio/tests/` および `tools/Studio/engine/tests/` 内の作例数・作例一覧を検証しているテスト
  - `README.md`、`docs/development-roadmap.md`、`docs/studio-vision.md`、`docs/studio-web.md`、`docs/studio-cli.md` 等の作例数・旧 C# PoC・`docs/poc.md` への参照記述（`docs/development-roadmap.md` の公開製品区分表にある旧 PoC 整理の記述も現状に合わせて更新する）。

### 1.2 不透明バイナリ定義の単一形式化と旧 C ABI 関数の廃止
- `src/native/definition.rs`：
  - 実行時専用の不透明バイナリ定義にある `DEFINITION_V1_HEADER`〜`DEFINITION_V6_HEADER` の出し分け・旧デコード分岐をすべて削除し、名前付きメッシュ・表面設定・フレームプログラムを統一して扱う **単一形式（`DEFINITION_V7_HEADER` ベースの最新 1 形式）** のみに一本化する。
- `src/native.rs` と `src/Interop/ScriptSaberNative.cs`：
  - 本番 PC Mod（`src/BeatSaberMod/`）および `tests/ScriptSaber.TestHarness/` から未使用の旧 C ABI 4 関数と対応 C# ラッパーを削除する：
    - `scriptsaber_build_v1`
    - `scriptsaber_material_v1`
    - `scriptsaber_build_part_v1`
    - `scriptsaber_part_material_v1`
  - 現行の 6 関数（`scriptsaber_open_v1`、`scriptsaber_mesh_info_v1`、`scriptsaber_build_mesh_v1`、`scriptsaber_mesh_surface_v1`、`scriptsaber_frame_program_v1`、`scriptsaber_evaluate_frame_v1`）と対応 C# ラッパーのみを残す。
  - Rust 公開 API（`src/lib.rs` の `open`、`build`、`build_handle`、`build_mesh` 等）は今回は変更しない。
- `src/native.rs` の単体テストおよび `tests/InteropSmoke/Program.cs` から旧 V1〜V6・旧 4 関数のテストを削除・置換し、単一バイナリ形式と現行 6 関数の検証へ整理する。
- `docs/windows-interop.md` を現行 6 関数と単一形式の前提に同期する。

### 1.3 Studio セッション TOML の単一バージョン化
- `tools/Studio/engine/src/session/snapshot.rs`：
  - `EDIT_STATE_VERSION (1)` / `EXECUTION_STATE_VERSION (2)` / `SHARED_STATE_VERSION (3)` のバージョン出し分け・旧バージョン読み分け分岐を廃止し、現行の最新スキーマ（`version = 4` の単一形式）のみに一本化する。
  - `[view]` や `[execution.requested]` 等を既定値一致時に省略する場合も、バージョン番号で分岐せず単一スキーマ内の任意テーブルとしてシンプルに扱う。
- `tools/Studio/tests/cli.rs`・`tools/Studio/tests/cli/handoff.rs` ほか Studio テスト群にある TOML v1〜v3 の書き分け・互換テストを単一スキーマの検証に置き換える。
- `docs/studio-cli.md`・`docs/studio-architecture.md` の TOML 形式説明を単一形式に同期する。

---

## 2. 今回やらないこと（非対象・手を出さないこと）

- `src/syntax/` と `src/analysis/` のパーサー統合（正式文法拡張の直前に別途行う）
- 暫定記法 `saber 0.0`（`green-prism`、`blade-and-handle`、`compact-prism-core`）の廃止
- `tools/Studio/engine/src/session.rs`、`tools/Studio/src/render.rs`、`tools/TestHarness/Common.ps1` のファイル分割リファクタ
- B2（ステップ実行・旧版表示・2D 断面と制御点ドラッグ）等の新機能追加

---

## 3. 検証・レビュー・完了条件

1. **Rust コア・C ABI・PC Mod 実機検証**：
   - Rust コア単体テスト（Linux Debug/Release、Windows x64 Release）、`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo doc --no-deps`
   - Windows `InteropSmoke` 合格、PC Mod Release ビルド（警告/エラー 0）
   - C ABI と Rust DLL を変更するため、Beat Saber 1.40.8 FPFC Solo（Etched Saber 全体作例）を 1 回実機検証し、定量合格後に PNG を目視確認する。
2. **Studio / Web 検証**：
   - `tools/Studio` ワークスペースの全 Rust テスト（Linux / Windows x64）
   - `studio-wasm` の `wasm32-unknown-unknown` Release ビルド（`-D warnings`）
   - `tools/Studio/web/` の `npm run typecheck`、`npm test`、`npm run build`、WebHarness（WSL / Windows、7 作例に更新後の全ゲート合格＋PNG 目視）
3. **独立レビューと締め作業**：
   - 独立した新規 Astra（high）でレビューを行い、削除した旧互換分岐・デッドコード・旧テストの取り残しがないことまで確認して承認を得る。
   - 変更をコミットし、本指示書を `.codex-inbox/対応済み/` へ移し、`.local-notes/引き継ぎ.md` を更新する。
