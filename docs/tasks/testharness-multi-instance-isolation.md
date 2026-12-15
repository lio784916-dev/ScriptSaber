---
phase: future
label: 検証基盤拡張
---

# T153: 実機テストサービスの `N >= 2` 並列化に向けた `LocalLow` 隔離・通常権限再検証

## 目的

[T152](hardware-test-service.md) で初期 `N = 1` として導入する実機テストサービスを将来 `N >= 2`（複数版同時回帰や並列実機確認）へ拡張するため、`%USERPROFILE%\AppData\LocalLow\Hyperbolic Magnetism\Beat Saber\` の共有競合を解消する隔離方式と通常権限での安定性を検証する。

## 既知の調査事実（先行実験済み）

- FPFC の 2 インスタンス同時起動自体は、別版（1.40.8＋1.39.1）および同版（1.40.8×2）ともに `Smoke` 12/12・`Motion` 4/4 が完走し、Unity Single Instance 転送や SteamAPI 強制終了は発生しない。`HarnessPlugin.cs` で `runInBackground = true` 済み、GPU ピーク 79%・VRAM 約 6.1 GB。
- 一方、`MenuCheck Handheld` の 2 並列実行で約 0.30 秒差で同一の `AppData\LocalLow\Hyperbolic Magnetism\Beat Saber\PlayerData.dat.tmp` へ書き込みが発生し、別版並列でも同じ共有領域を取り合うことが判明している。
- 1.34.2・1.29.1 の並列起動および通常権限での `MenuCheck Save` / `Handheld` の並列安定性は未検証。

## やること・受け入れ条件

- [ ] `AppData\LocalLow` およびレジストリ（`HKCU\Software\Hyperbolic Magnetism\Beat Saber`）をインスタンスごとに確実に隔離する方式（専用 Windows ユーザー／別プロファイル等）を検証する
- [ ] 通常権限の隔離環境で 2 並列（同版・別版、および 1.34.2 / 1.29.1）の `Smoke`・`Motion`・`MenuCheck Save`・`Handheld` を連続実行し、`PlayerData.dat` のハッシュ破損・ロック例外・フレークがないことを確認する
- [ ] 安全に並列運用できる条件が成立すれば実機テストサービスのスロット上限を `N >= 2` へ拡張する方針を合意する
