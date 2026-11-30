# DECISIONS T001

SPEC の範囲内で、実装が自分で決めたこと。追記のみ。

<!-- 書式
## D1（S2）<短い題>
- 判断：
- 理由：
- 影響範囲：<ファイル・挙動>
-->

## D1（S2）WebHarness を動かすための WSL 側 OS ライブラリーの導入

- 判断：WSL の Ubuntu に、Playwright が要求する Chromium の OS ライブラリーを `node_modules/.bin/playwright install-deps chromium`（内部は `apt-get`）で導入した。リポジトリの依存（`Cargo.toml`・`package.json`・`package-lock.json`）は変えていない。
- 理由：Windows に `wasm32-unknown-unknown` がなく、SPEC の制約どおり `web-test`・`web-harness` を WSL で実行した。WSL の Chromium は `libnspr4.so` などを欠いて起動できず、ハーネスが起動段階で失敗した。導入前のゲート数・画像数・シナリオには影響しない。
- 影響範囲：WSL の OS 環境のみ。リポジトリのファイル、`requiredGates`・`requiredImages`、判定内容は変えていない。

## D2（S2）`npm run harness` の実行ディレクトリ

- 判断：`web-test` と `web-harness` は WSL の `tools/Studio/web` で実行した（`npm run typecheck`、`npm test`、`npm run build`、`npm run harness`）。`npm test` と `npm run build` の `pretest`/`prebuild` で WASM もあわせて再ビルドされる。
- 理由：COMMANDS.md の注記どおり、Windows に wasm ターゲットがないため。`node_modules` も WSL（Linux）向けに導入済み。
- 影響範囲：なし（成果物は `target/` 以下、Git 管理外）。
