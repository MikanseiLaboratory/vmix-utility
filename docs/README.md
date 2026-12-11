# vmix-utility docs

vmix-utility の公式ドキュメント（Astro Starlight）。公開先は <https://vmix-utility.mikansei.dev/>。

## 開発

```sh
cd docs
npm ci
npm run dev
```

## ビルド

```sh
cd docs
npm run build
npm run preview
```

## 記事を追加する

1. `src/content/docs/` に Markdown を追加する
2. `astro.config.mjs` の `sidebar` に追記する
3. 画像は `public/images/` に置き、`/images/...` で参照する

## 構成

| パス | 内容 |
| --- | --- |
| `src/content/docs/index.md` | はじめに、前提、用語 |
| `src/content/docs/multiviewer.md` | Multiviewer の使い方 |
| `src/content/docs/presets.md` | マルチビュープリセット（レイヤー座標） |
| `src/content/docs/streamdeck.md` | Stream Deck から操作する |
| `public/images/` | スクリーンショット |
