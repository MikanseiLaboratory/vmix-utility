---
title: Stream Deckから操作する
description: vmix-utilityの機能をStream Deckから呼ぶときの選び方。推奨は専用プラグインです。
---

vMixの操作をStream Deckに割り当てる方法は3つあります。迷ったら専用プラグインを使ってください。押した結果がキーに返るため、現場での取り違えが減ります。

## 推奨: vMix Remote for Stream Deck

vMixの入力とミックスを一覧から選んでキーに割り当てるプラグインです。vMix側にShortcutを登録する必要がなく、キーの表示もvMixの状態に追従します。複数のvMixを登録して切り替えられます。

| 項目 | 要件 |
| --- | --- |
| 配布 | [GitHub Releases](https://github.com/MikanseiLaboratory/streamdeck-studiocoast-vmix/releases/latest)の`.streamDeckPlugin` |
| Stream Deck | 7.1以降 |
| vMix | 22以降。設定 → Web Controller → TCP APIを有効化（8099） |
| OS | Windows 10 / 11（64bit）、macOS 13以降 |

最初のキーを置くと`127.0.0.1:8099`が候補に表示されます。別PCのvMixはIPアドレスで追加してください。接続できないときはキーがConnectingのままになります。原因はインスタンスのカードに表示され、`%APPDATA%\Elgato\StreamDeck\logs\dev.mikanseilaboratory.vmix.log`にも出力されます。

## 代替1: Websiteアクション

Stream Deck標準のWebsiteアクションに、vMixのShortcut URLを貼り付ける方法です。URLはvmix-utilityのShortcut Generatorで組み立てられます。

決まった1つの動作を1つのキーに割り当てるだけなら、これで十分です。押した結果はキーに返らず、長押しやダブルクリックは設定できません。URLを開くのはStream Deckが動いているPCのブラウザです。vMixが別PCにある場合は、Stream Deck側のPCから到達できるアドレスを入力してください。

## 代替2: Advanced HTTPプラグイン

HTTPリクエストを送信するプラグインから、vMixのAPIを直接呼び出す方法です。

```text
http://192.168.3.10:8088/api/?Function=Cut
http://192.168.3.10:8088/api/?Function=OverlayInput1&Input=3
http://192.168.3.10:8088/api/?Function=StartRecording
```

1つのキーで複数のリクエストを送りたいときや、既存のShortcutを流用したいときに向いています。状態の取得は自分で組む必要があります。

## どれを使うか

| やりたいこと | 選ぶもの |
| --- | --- |
| 入力の切り替えや、録画・配信の開始・停止をキーに割り当てたい | 専用プラグイン |
| いま本番に出ている入力をキーの表示で確認したい | 専用プラグイン |
| 本番系と予備系のvMixを切り替えたい | 専用プラグイン |
| プラグイン不要で制御したい | Websiteアクション |
