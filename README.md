# ScriptSaber

**セイバーはテキスト一本。仕様は公開。実装はオープンソース。制作方法は自由。**

ScriptSaber は、Beat Saber のカスタムセイバーを **自己完結した単一のプレーンテキストファイル（`.scriptsaber`）** として記述・配布・利用するための、オープンな記述言語と PC 版 Beat Saber 向け Mod を開発するプロジェクトです。

PC Mod は開発中で、現行作例は Windows x64 の Beat Saber 1.40.8 のソロプレイで利用できます。言語の正式仕様は今後確定します。ScriptSaber Studio の Web 版は、ローカルの静的ビルドから起動し、七つの内蔵作例や自分の本文を補完・診断付きで編集しながら左右の形状を確認できます。CLI では操作ごとの形状の PNG 出力、TOML での制作状態の共有、AI 相談用の出力と回答の適用を使えます。

## 特徴

- **単一テキストで完結。** ソーステキストそのものを配布します。セイバーの制作はテキストエディターなど任意のツールで行えます。
- **形状・材質・動きに応じた色。** 角柱・円柱・輪郭の押し出しを組み合わせ、部品ごとに材質を設定できます。縞やシード付きノイズを描画し、左右それぞれのセイバーの速度で部品の色を更新できます。
- **再利用できる Rust コア。** `scriptsaber-core` が構文の解釈、メッシュ生成、フレーム評価を担当します。C# の PC Mod は Windows DLL を呼び出し、結果を Unity の描画に反映します。
- **外観の差し替え。** 当たり判定やスコア計算、コントローラー追跡は Beat Saber が担当します。

## 動作する記述例

左右のセイバーを緑色の角柱にする、現行実装の作例です。[サンプルファイル](examples/green-prism.scriptsaber)

```text
saber 0.0

blade {
    box { size = (52mm, 32mm, 700mm) }
    material {
        color = #40C080
        emission = 1.5
    }
}
```

## ドキュメント

- [PC 版 Mod のビルド・インストール手順](docs/pc-mod.md)
- [ScriptSaber Studio の完成像](docs/studio-vision.md)
- [ScriptSaber Studio Web のビルド・使い方・実ブラウザー検証](docs/studio-web.md)
- [ScriptSaber Studio CLI の内蔵作例、シーン描画と AI 協調](docs/studio-cli.md)
- [PC 版 Mod で角柱の色と発光を指定する](docs/pc-mod.md#角柱の色と発光)
- [刃と柄に個別の形状・材質を指定する](docs/pc-mod.md#刃と柄を組み合わせる) · [2 部品の DSL サンプル](examples/blade-and-handle.scriptsaber)
- [Etched Saber の先細りの刃を作る](docs/pc-mod.md#輪郭を押し出して先細りの刃を作る) · [動作する刃の作例](examples/etched-blade.scriptsaber)
- [Etched Saber の部品を組み合わせる](docs/pc-mod.md#名前付きの部品を組み合わせる) · [動作する静的な作例](examples/etched-saber-static.scriptsaber)
- [Etched Saber のリブの色を左右の速度で変える](docs/pc-mod.md#左右の速度でリブの色を更新する) · [動作する速度連動の作例](examples/etched-saber-motion.scriptsaber)
- [Etched Saber の模様と MatCap を組み合わせる](docs/pc-mod.md#模様と-matcap-を組み合わせる) · [動作する全体作例](examples/design/etched-saber.scriptsaber)
- [初期構想と当時の仮文法](docs/concept.md)

## 今後の予定

PC 版 Mod と公式の ScriptSaber Studio を実用水準に仕上げることが当面の目標です。Studio は Web 版の表面描画、ステップ実行、断面編集などを仕上げて GitHub Pages で公開し、その後に共通 UI を Windows 専用ウィンドウへ組み込みます。Studio の言語処理には Mod と同じ `scriptsaber-core` を使い、第三者向けの API は両製品の仕様が定まってから整備します。[開発ロードマップとコア設計方針](docs/development-roadmap.md)

## ライセンス

[MIT License](LICENSE)
