# ScriptSaber Studio Windows ローカル版

共通のエディターと 3D／2D プレビューを WebView2 の専用ウィンドウで使えます。UI の静的アセットは exe に含まれ、ネイティブの `studio-engine` は同じホスト内で動きます。[Studio の配布とアダプター](studio-architecture.md#配布とアダプターの構成)

## 準備とビルド

実行には Windows x64 と WebView2 Runtime が必要です。ビルドには Rust 1.88 以上の `x86_64-pc-windows-msvc` ツールチェーン、MSVC の C++ ビルドツールと Windows SDK、Node.js 22.18.0 以上と npm を使います。共通 UI の本番ビルドには Rust の WASM ターゲットも必要です。

リポジトリのルートから PowerShell で実行します。

```powershell
rustup target add wasm32-unknown-unknown
Push-Location .\tools\Studio\web
npm ci
npm run build
Pop-Location

$env:RUSTFLAGS = '-D warnings -C target-feature=+crt-static'
cargo build --locked --release --target x86_64-pc-windows-msvc --manifest-path .\tools\Studio\desktop\Cargo.toml
```

既定の出力先は `tools/Studio/desktop/target/x86_64-pc-windows-msvc/release/scriptsaber-studio-desktop.exe` です。UI の変更を反映するには `npm run build` の後に exe を再ビルドします。WebView2 Runtime がある PC では生成した exe を単体で起動できます。

## 開く・編集する・保存する

exe を起動すると Etched Saber が開きます。PowerShell から起動時にファイルを渡すこともできます。

```powershell
& .\tools\Studio\desktop\target\x86_64-pc-windows-msvc\release\scriptsaber-studio-desktop.exe .\examples\green-prism.scriptsaber
```

- **Open file** またはエディターへのドラッグ＆ドロップで `.scriptsaber` を開きます。
- **Save source** で編集した本文を元のファイルに上書きします。作例や復元したセッションでは、初回の保存時にファイル名と保存先を選びます。保存に成功すると **Modified** が消えます。UTF-8 の BOM と本文の改行は保持します。
- **AI / Share** の **Session TOML** でスナップショットを表示し、**Save .toml** で書き出します。`.toml` を開くか、同じタブの復元欄に貼り付けると、本文と停止位置、プレビュー設定を復元できます。復元後のソース保存先は初回の **Save source** で指定します。

[共通の編集・プレビュー操作](studio-web.md#作例を編集する)

## 自動検証

単体テストではコマンドの往復、UTF-8 本文の保存、失敗や取り消し後の状態、TOML の復元を確認します。専用ウィンドウの統合テストは Windows の対話デスクトップで実行します。初回描画、IPC の応答、外部リクエストと WASM リクエストが 0 件であることを調べ、制限時間内の正常終了を確認します。

```powershell
cargo test --locked --target x86_64-pc-windows-msvc --manifest-path .\tools\Studio\desktop\Cargo.toml
cargo test --release --locked --target x86_64-pc-windows-msvc --manifest-path .\tools\Studio\desktop\Cargo.toml --test window -- --ignored
```
