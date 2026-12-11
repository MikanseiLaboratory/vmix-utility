---
title: Multiviewer
description: vMixのマルチビューに本番・プレビューの枠、入力名、音声メーターを重ねる手順。
---

Multiviewerは、vMixのマルチビューに本番・プレビューの枠、入力名、音声メーターを重ねるブラウザページです。

## 準備: HTTPサーバーを有効にする

設定 → HTTPサーバーを開き、「HTTPサーバーを使う」をオンにします。

vMixと同じPCだけで使う場合は、NICに「このPC (127.0.0.1)」を選びます。別PCから開く場合は、LAN側のアドレスを選んでください。

![設定画面のHTTPサーバー。ポート8089、NICはこのPC](/images/multiview-utility-settings.png)

## 手順1: Blank入力のLayersでレイアウトを組む

Multiviewer機能の利用には、シーンとして複数のレイヤーが設定されているBlank入力が必要です。

Blank入力の設定を開き、Layersタブで、並べたい入力をレイヤー1から順に割り当てます。位置は、右上の標準レイアウトか、[マルチビュープリセット](/presets/)の`.vMixLayout`をImportして決めます。

![vMixのLayersタブ。レイヤー1〜4にCAM、レイヤー5にBrowser](/images/multiview-layers.png)

## 手順2: 最後のレイヤーを空けておく

Layer 10を専用のレイヤーとして使用するため、Layer1~9をレイアウト設定に使用します。

あわせて、このBlank入力の番号を控えます。

## 手順3: URLをコピーしてWeb Browser入力に追加する

vmix-utilityのMultiviewを開き、接続先のvMixと手順1で組んだBlank入力を選んで「コピー」を押します。

![vmix-utilityのMultiviewページ。入力の選択とURL、コピーのボタン](/images/multiview-utility-page.png)

コピーされるURLは次の形です。

```text
http://127.0.0.1:8089/multiview?host=127.0.0.1&input=5
```

`host=`はvMix本体のアドレス、`input=`は控えた入力番号です。Blank入力を選ぶと`input=`にはGUIDが入りますが、入力番号に書き換えても動きます。

vMixのAdd InputからWeb Browserを選び、コピーしたURLを貼り付けます。WidthとHeightは1920×1080にしてください。

![vMixのWeb Browser入力。URLとWidth 1920、Height 1080](/images/multiview-browser-input.png)

## 手順4: 最後のレイヤーにWeb Browser入力を割り当てる

もう一度Blank入力のLayersタブを開き、Layer10に、手順3で追加したWeb Browser入力を割り当てます。

## 完成

以上の手順で完成です。PreviewInput、OutputInputを使用すれば、さらに本格的なマルチビューの構築が可能になります。

![完成したマルチビュー。4分割に枠と入力名、音声メーター](/images/multiview-output.png)

## うまくいかないとき

**真っ暗で枠が出ない**
URLの`input=`が、レイヤーを組んだBlank入力を指しているか確認してください。番号が違う場合は「Input 5 was not found」、レイヤーが空の場合は「has no layers」と画面中央に表示されます。どちらも表示されない場合は、vMixへの接続が切れています。

**枠が映像とずれる**
枠はvMixのレイヤー位置をそのまま使います。LayersタブでPan / ZoomとWidth / Heightを確認してください。プリセットを適用したあとに個別のレイヤーだけ動かすと、その1枚だけずれます。

**URLが開けない**
まずブラウザで直接URLを開いて確認してください。開けない場合、HTTPサーバーがオフか、ポート番号が違っている可能性があります。そのほか、NICが127.0.0.1のまま別PCから開いている場合や、ファイアウォールで遮断されている場合も開けません。

**重い**
1920×1080で毎秒描き直すため、vMixに負荷がかかります。解像度を1280×720に下げる、`meters=0`と`status=0`で表示を切る、の順に試すと軽くなります。
