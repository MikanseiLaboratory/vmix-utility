# v3.0.0-alpha.1

GPUI 版 `app-gpui` の Windows x64 テストビルドです。

## 使い方

1. ZIP を展開する
2. `vmix-utility-gpui.exe` を実行する
3. 同じフォルダの `icon-128.png` を削除しない（サイドバー/About のロゴに使用）

未署名のため、初回起動時に Windows SmartScreen の警告が出る場合があります。
配布元を確認したうえで実行してください。

## 主な確認ポイント

- Connections で vMix に接続し、Input / List / Seeker が更新されるか
- Shortcut のカテゴリ、特殊ターゲット、None、手入力 Input、batch の Script/key コピー
- Seeker の +1f / -1f、+5s、ms 指定、Mark In/Out
- Logs の追従、レベル/ソース絞り込み、一時停止、ファイルログ
- Settings の Bind/NIC、Auto テーマ、密度、HTTP サーバー状態
- 狭いウィンドウでのアイコンレール
- About のビルド情報、ロゴ、クレジット

## 既知の制限

- スライダー本体は permille 精度。ms の精密指定は ms 入力欄を使用
- 実機 vMix の全書き込み操作の回帰は未完了
- 署名・インストーラは未提供（ZIP 配布）
- PR #313 は未マージ

## 検証済み

- core 19 / app 6 tests
- 実機 vMix 30 で Seeker の +5秒書き込みを確認
- exe アイコンと VersionInfo の埋め込み
