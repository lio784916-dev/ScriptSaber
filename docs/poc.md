# PC 版のビルドと最小言語の実機確認

初期 C# PoC の記録。現在のビルド・配置は [PC Mod の手順](pc-mod.md) を参照する。

対象は PC 版 Beat Saber 1.40.8（Unity 2022.3.33f1、BSIPA 4.3.6）です。ソロプレイでファイルから角柱を生成し、左右のセイバーのモデルに適用します。

## ビルドと配置

Windows の .NET SDK と .NET Framework 4.7.2 Targeting Pack を使用します。PowerShell でリポジトリのルートから実行します。`$beatSaberDir` には BSIPA が入っている 1.40.8 のインスタンスを指定してください。

```powershell
$beatSaberDir = 'C:\path\to\BSManager\BSInstances\1.40.8'
dotnet build .\src\BeatSaberMod\ScriptSaber.csproj -c Release "-p:BeatSaberDir=$beatSaberDir"
```

ゲームを終了し、出力の `src/BeatSaberMod/bin/Release/net472/ScriptSaber.dll` をインスタンスの `Plugins` に置きます。[サンプル](../examples/compact-prism.scriptsaber)をインスタンスの `UserData/ScriptSaber/active.scriptsaber` にコピーします。

## 記法 0.1

```text
saber "Compact Prism" version 0.1 {
    part blade {
        box width=52mm depth=32mm length=700mm
        color = player.color
    }
}
```

- UTF-8（BOM は任意）の単一ファイルで、上限は BOM を含めて 65,536 バイトです。空白とタブ、改行、行末までの `//` コメントを使えます。キーワードとフィールドの順序は例のとおりで、大文字と小文字を区別します。
- 名前は空白だけの文字列を除く、1 行の引用符付き文字列です。最大 64 UTF-16 コード単位で、エスケープ記法はありません。
- 寸法は ASCII 数字の整数部と任意の小数部で表します。数値は小数点を含めて最大 28 文字です。単位は数値の直後に `mm`、`cm`、`m` のいずれかを付けます。幅と奥行きは 1〜500 mm、長さは 10〜2,000 mm です。
- 角柱は標準セイバーの刃元から刃先方向に伸びます。幅はメッシュのローカル X、奥行きは Y、長さは +Z です。X/Y の中心は刃元に揃います。
- `player.color` は左右それぞれのゲーム内カラーを使います。固定色は `#RRGGBB` で指定できます。色と寸法は生成モデルに適用され、トレイル・判定・スコアの処理はゲーム標準のままです。

ファイルはソロ曲のシーンごとに初回のモデル初期化時に読み込みます。編集中の内容を反映するには、メニューに戻って曲を開始します。ファイルがない場合や記述に問題がある場合は、標準モデルでプレイできます。構文・値のエラーは行と列を BSIPA のログに記録します。

## 実機確認

1. BSManager から対象インスタンスを起動し、BSIPA のログに `ScriptSaber ready for standard solo play.` が出ることを確認します。
2. サンプルを配置した状態で Fatal（Easy）を開始します。左右に短く太い角柱が表示され、手の動きと色に追従することを確認します。完走・途中終了でメニューに戻り、次の曲でも角柱が表示されることを確認します。
3. メニューで `active.scriptsaber` の末尾に文字を追加して次の曲を開始します。標準モデルが表示され、BSIPA のログに行・列付きの診断が出ることを確認します。ファイルを元に戻して曲を開始し、角柱が再表示されることを確認します。
