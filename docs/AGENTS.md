# vmix-utility docs

Astro Starlight で作ったドキュメントサイトです。公開先は <https://vmix-utility.mikansei.dev/>。

このディレクトリで作業するエージェントは、以下のルールに従ってください。

## 構成

| パス | 内容 |
| --- | --- |
| `src/content/docs/index.md` | はじめに、前提、用語 |
| `src/content/docs/multiviewer.md` | Multiviewer の使い方（公開済み） |
| `src/content/docs/presets.md` | マルチビュープリセット（公開済み） |
| `src/content/docs/streamdeck.md` | Stream Deck 連携（公開済み） |
| `src/content/docs/guide/*.md` | アプリの画面ごとのガイド（下書き） |
| `public/images/` | スクリーンショット |
| `astro.config.mjs` | サイト設定とサイドバー |

## 下書きの扱い

- frontmatter に `draft: true` があるページは、開発サーバーでのみ下書きバナー付きで表示され、本番ビルドには含まれません。
- 書き終えたら `draft: true` を消してください。
- サイドバーは `guide/` を自動生成しているので、ファイルを追加するだけで並びます。順序は frontmatter の `sidebar.order` で決まります。
- `draft: true` のページを `astro.config.mjs` の `sidebar` に slug で直接書かないでください。本番ビルドで「slug が存在しない」エラーになります。

## 書くときのルール

- です・ます調で統一する。表のセルも同じ調子にそろえる。
- 一文は短く、1文に1つのことを書く。
- 用語は次に統一する: vMix / vmix-utility / Multiviewer / Web Browser 入力 / Blank 入力 / レイヤー / Shortcut URL / 専用プラグイン。
- UI のラベルは画面の表記をそのまま使う（例: `HTTPサーバー`、`Layers`、`Input Settings`、`設定を適用`）。
- 確認していない仕様を断定しない。「未確認」と明記するか、書かない。
- 見出しと frontmatter は、内容を変える理由がない限り触らない。
- コードブロック、URL、ポート番号、数値を変更しない。

## 確認

```sh
npm ci          # 初回のみ
npm run dev     # 下書きも含めて確認できる
npm run build   # 本番ビルド。下書きは含まれない
```

## 公開

`master` にマージすると `.github/workflows/docs.yml` がビルドし、GitHub Pages にデプロイします。

## ブランチ

PR のマージ前は `docs/wiki` ブランチで作業しています。メインのクローンが別ブランチのときは、次の worktree を使ってください。

```sh
cd ../../vmix-docs-worktree/docs
```

マージ後はメインのクローンを `master` に切り替えれば、そのまま `docs/` で作業できます。
