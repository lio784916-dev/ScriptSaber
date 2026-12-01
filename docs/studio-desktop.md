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
& .\tools\Studio\desktop\target\x86_64-pc-windows-msvc\release\scriptsaber-studio-desktop.exe .\examples\blade-and-grip.scriptsaber
```

- **Open file** またはエディターへのドラッグ＆ドロップで `.scriptsaber` を開きます。
- **Save source** で編集した本文を元のファイルに上書きします。作例や復元したセッションでは、初回の保存時にファイル名と保存先を選びます。保存に成功すると **Modified** が消えます。UTF-8 の BOM と本文の改行は保持します。
- **AI / Share → AI Prompt** で **Save PNG** を押すと、現在の3Dプレビューを画像に保存できます。チャットに貼り付けるには **Copy image** を使います。
- **AI / Share** の **Session TOML** でスナップショットを表示し、**Save .toml** で書き出します。`.toml` を開くか、同じタブの復元欄に貼り付けると、本文と停止位置、プレビュー設定を復元できます。復元後のソース保存先は初回の **Save source** で指定します。

[共通の編集・プレビュー操作](studio-web.md#作例を編集する)

## 開いているウィンドウを CLI から操作する

専用ウィンドウを `--pipe` 付きで起動すると、自分で付けたパイプ名で接続できます。省略時の名前は `scriptsaber-studio-<PID>` です。パイプを開けるのはウィンドウを起動した Windows ユーザーです。CLI のビルド方法は [Studio CLI](studio-cli.md#windows-x64-用にビルドする) を参照してください。

次の例はリポジトリのルートで実行します。起動したウィンドウに Etched Saber が表示されたら、同じ PowerShell から残りのコマンドを実行します。

```powershell
$desktop = '.\tools\Studio\desktop\target\x86_64-pc-windows-msvc\release\scriptsaber-studio-desktop.exe'
Start-Process -FilePath $desktop -ArgumentList '--pipe', 'etched-demo'
```

```powershell
$studio = '.\target\x86_64-pc-windows-msvc\release\scriptsaber-studio.exe'
& $studio live --pipe etched-demo status
& $studio live --pipe etched-demo speed right 6
& $studio live --pipe etched-demo step 4
```

`status` で現在の版を確認でき、`step 4` でウィンドウの停止位置が変わります。ローカルファイルを開いて編集した場合は、`save` でそのファイルに書き戻せます。作例や TOML を復元した直後は、まずウィンドウの **Save source** で保存先を選びます。

`dump` は現在のセッション TOML を標準出力へ返します。`restore` の相対パスはウィンドウの作業ディレクトリを基準に解決します。CLI を別の場所から起動したときは絶対パスを指定してください。引用符の多い置換や長いコマンドは、`live --pipe etched-demo --stdin` に UTF-8 の標準入力で 1 コマンドを渡し、EOF で送信できます。

IME 変換やドラッグの最中、または **AI / Share** を開いている間は、CLI の変更コマンドに使用中エラーを返します。操作を確定するかダイアログを閉じてから再実行します。`status` などの照会は、その時点の Engine の状態を返します。

## 自動検証

単体テストではコマンドの往復、UTF-8 本文の保存、失敗や取り消し後の状態、TOML の復元を確認します。Windows の対話デスクトップで行う統合テストでは、初回描画、IPC の応答、外部・WASM リクエスト各 0 件と正常終了を確認します。別プロセスの CLI から本文・停止位置・カメラを変え、ウィンドウの表示と保存バイト列を照合します。IME 変換中の競合とクライアントの途中切断も対象です。画像の書き出しでは、WebView2 が実際に保存した PNG を確認します。

先に CLI をビルドします。別の出力先を使う場合は `SCRIPTSABER_STUDIO_TEST_CLI` に CLI の絶対パスを設定します。

```powershell
cargo build --locked --release --target x86_64-pc-windows-msvc --target-dir target --manifest-path .\tools\Studio\Cargo.toml -p scriptsaber-studio
cargo test --locked --target x86_64-pc-windows-msvc --manifest-path .\tools\Studio\desktop\Cargo.toml
cargo test --release --locked --target x86_64-pc-windows-msvc --manifest-path .\tools\Studio\desktop\Cargo.toml --test window -- --ignored
```
