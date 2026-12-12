# Windows DLL と C# の接続

PC Mod と Windows デスクトップは、`crates/ffi/` からビルドした同じ `scriptsaber.dll` をロードする。PC Mod はゲーム直下の `Libs/Native/scriptsaber.dll` をパスで指定してロードし、C ABI の公開関数を解決する。プラグイン本体の `Plugins/ScriptSaber.dll` は別ディレクトリへ配置する。[統合ランタイム C ABI v1](unified-runtime-abi.md)

## 検証

Windows x64 の Rust MSVC ツールチェーン、Visual Studio の C++ ビルドツール、.NET 8 SDK を用意し、リポジトリのルートで実行する。

```powershell
cargo build --offline --locked --release --target x86_64-pc-windows-msvc -p scriptsaber
dotnet run --project mod/InteropSmoke/InteropSmoke.csproj --configuration Release
```

InteropSmoke と PC Mod は、`crates/abi` から生成した C# の宣言を共有する。デスクトップは同じ定義から生成した C ヘッダーを使う。[ABI 宣言の生成と検査](commands.md#abi-宣言の生成と検査)

InteropSmoke は日本語 SDF の線形 R8 ページ、クリップ付きメッシュ、52 × 32 × 700 mm の左右の角柱、名前と材質、曲内通知、評価色、トレイル断面と色・Bloom を照合する。容量不足時は必要件数が得られ、呼び出し側のデータバッファに書き込まれないことも確認する。別の DLL へ切り替える場合は `-p:ScriptSaberNativeDll=<scriptsaber.dll のパス>` を指定できる。

## セッションと所有権

C# が DLL のセッションと各出力配列を所有する。配列を固定する区間は呼び出し中に限る。同一セッションでサイズの照会とコピーを連続して行い、その間の入力追加や更新を避ける。ゲーム内ビューワーは Unity のメインスレッドで入力、I/O、画面の再描画を順に処理する。通常ソロの実行セッションは曲の開始時に最新の `runtime-state.json` とソースを読み込み、曲のシーンから離れると破棄する。
