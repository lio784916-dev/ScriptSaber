# DECISIONS T003

SPEC の範囲内で、実装が自分で決めたこと。追記のみ。

## D1（S3）「実行環境の準備」の節の置き場所
- 判断：`tasks/COMMANDS.md` の最初のコマンド表（「Rust コア」）の前に置く。PowerShell 5.1 の注意の直後。
- 理由：SPEC の設計 3 が「最初のコマンド表の前か『全体確認』の前のどちらか」と実装に委ねている。どのコマンドを実行する前にも読ませたい規則なので、冒頭側に置く。
- 影響範囲：`tasks/COMMANDS.md` の節の並びだけ。既存の ID と `full` の構成は変えていない。

## D2（S2・S3）実行した環境準備のコマンド
- 判断：なし。`npm ci` も `playwright install chromium` も実行しなかった。
- 理由：WSL の Ubuntu に Node.js、Rust と `wasm32-unknown-unknown`、`node_modules/`、Playwright 1.65.1 の Chromium がそろっていた。SPEC の 3 の対象 2 条件（Chromium の欠落、Playwright のバージョン変更）に当たらなかった。
- 影響範囲：なし。
