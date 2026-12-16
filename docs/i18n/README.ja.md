![JSON Editor · macOS 15+ · Apple Silicon](../../docs/assets/banner.svg)

[English](../../README.md) · [Polski](../../docs/i18n/README.pl.md) · [Deutsch](../../docs/i18n/README.de.md) · [Español](../../docs/i18n/README.es.md) · [Italiano](../../docs/i18n/README.it.md) · [Français](../../docs/i18n/README.fr.md) · [Português](../../docs/i18n/README.pt-BR.md) · [Українська](../../docs/i18n/README.uk.md) · **日本語** · [简体中文](../../docs/i18n/README.zh-CN.md) · [한국어](../../docs/i18n/README.ko.md)

# JSON Editor

JSON Editor は API レスポンス、設定ファイル、エクスポートしたデータを Mac 上で扱うエディタです。ツリーで値を変更すると、対応するテキストをすぐに確認できます。Rust のインデックスが原文の位置を記録するため、ほかの数値の表記、キーの順序、重複したキーが保たれます。

**開発プレビュー · 0.1.5**  ·  macOS 15+  ·  Apple Silicon  ·  [MIT](../../LICENSE)

**[Apple Silicon 版をダウンロード · DMG](https://github.com/stelmach-systems/json-editor/releases/download/v0.1.5/JSON-Editor-0.1.5-arm64.dmg)** · [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases)

DMG を開き、JSON Editor を「アプリケーション」にドラッグします。更新は About で確認できます。Apple の公証を受けていないため、macOS が起動をブロックする場合があります。

[起動方法](#start) · [操作例](#orbit) · [機能](#tools) · [大きなファイル](#size) · [ショートカット](#keys) · [開発](#dev) · [FAQ](#faq)

> GitHub でソースコードを配布しています。大切なファイルはバックアップしてください。M4 と macOS 15 での検証は今後行う予定です。画面表示は英語とポーランド語に対応し、ライト、ダーク、システム設定から選べます。

![テキストとツリーで同じ項目を選択した例](../../docs/assets/editor.svg)

<a id="start"></a>

## 起動方法

Apple Silicon 搭載の Mac と macOS 15 以降が必要です。次のツールを用意します。

- Xcode Command Line Tools (`xcode-select --install`)
- [Rust](https://rustup.rs/) · stable
- [Node.js](https://nodejs.org/) 22.13+ · npm

```sh
git clone https://github.com/stelmach-systems/json-editor.git
cd json-editor/app
npm ci
npm run tauri dev
```

⌘O またはウインドウへのドロップで開きます。Quick Look を使うには Xcode をインストールし、Control‑C でサーバーを停止して `app/` から次のコマンドを実行します。

```sh
cd ..
scripts/bundle-macos.sh
```

<a id="orbit"></a>

## 操作例

1. [orbit.json](../../examples/orbit.json) を開いて `probes` を展開します。2 番目のオブジェクトが Europa です。
2. ⌘P で `$.probes[1].online` を検索します。ツリーが展開され、原文の `false` が選択されます。
3. 値を `true` に変更し、`9007199254740993` と `2.370` を確認します。パスを JSONPath、JSON Pointer、jq、JavaScript の形式でコピーできます。

![online を表す 3 種類のパス](../../docs/assets/paths.svg)

4. ⌘Z で元に戻し、[orbit-next.json](../../examples/orbit-next.json) を開いて ⌘D で両方のタブを選びます。**Data** では差分が 1 件表示され、**Lines** では空白の違いも確認できます。矢印で変更を 1 件ずつ適用できます。

![値が 1 つだけ違う比較例](../../docs/assets/compare.svg)

<a id="tools"></a>

## 機能

**編集**　項目の移動、複製、型の変更、指定したフィールドでの配列の並べ替えができます。修復や置換の前に結果をプレビューし、選択範囲の整形や圧縮もできます。

**検索**　ツリーを絞り込み、ブックマークを追加して `$.probes[*].name` を試せます。JSONPath の一部とローカルの jq に対応します。表を絞り込んだ後、表示順に CSV を書き出せます。

**検証**　ローカルの JSON Schema、同梱の 4 種類、SchemaStore から選んで取得したスキーマを使えます。ローカル参照ではスキーマと同じフォルダやサブフォルダの JSON ファイルを開けます。サンプルから TypeScript の型や Swift Codable モデルを生成できます。

**形式**　JSON、JSONC、JSON5、JSON Lines を個別に検証します。YAML、TOML、XML はテキストを編集し、ツリーで確認できます。文字列内の JSON、Unix 時刻、Base64 も確認できます。

**履歴**　タブ、ディスク上のファイル、Git HEAD、最大 100 件のローカル履歴を比較できます。復元した内容は ⌘S で保存します。データの差分表示はページごとに最大 200 件です。

入力中に下書きが保存されます。下書きが破損している場合、前回のローカルセッションのコピーからタブの復元を試みます。保存する前に通知と復元された内容を確認してください。

<a id="size"></a>

## 大きなファイル

20 MiB 以下ではテキストとツリーを並べます。20 MiB を超える場合、または 10 MiB を超えて 1 MiB より長い行がある場合はツリー編集を優先します。1,000,000,000 バイトを超えると 64 KiB 単位の読み取り専用表示になります。計測対象は解析とインデックス作成のみです。

[jsonbench](../../scripts/bench-macos.sh) · Apple M5 · macOS 27.0.1 · 99 MiB · 5 333 331 nodes · 159.39 ms (Rust parser + index, n = 1)

数百万行のツリーでは、フィルターの横で展開する深さを選択してください。エディターは512行ごとに位置を記録し、スクロールに合わせて表示範囲の行を再構成します。

<a id="local"></a>

## プライバシー

アカウントは不要で、利用状況の送信もありません。下書きや履歴に元の内容が残ることがあります。URL の読み込みやスキーマの取得時に通信します。手動で更新を確認すると、GitHub の `main` ブランチとバージョン番号およびビルド番号を比較します。インストーラはダウンロードしません。

<a id="keys"></a>

## ショートカット

| キー | 操作 |
| --- | --- |
| <kbd>⌘K</kbd> | コマンド一覧 |
| <kbd>⌘P</kbd> | パス検索 |
| <kbd>⌘D</kbd> | 比較 |
| <kbd>⌘F / ⇧⌘H</kbd> | 検索と置換 |
| <kbd>⇧⌘F</kbd> | 整形 |
| <kbd>⇧⌘I</kbd> | 値の確認 |
| <kbd>⇧⌘O</kbd> | 整理 |
| <kbd>⇧⌘B</kbd> | ブックマーク |
| <kbd>⌘[ / ⌘]</kbd> | 戻る・進む |
| <kbd>⇧⌘1 / ⇧⌘2</kbd> | テキスト・ツリー |

<a id="dev"></a>

## 開発

`app/` で `npm ci` を実行後、Xcode、Python 3、OpenSSL を用意してプロジェクトのルートでテストします。

[jsoncore](../../crates/jsoncore) · [Tauri 2](../../app/src-tauri) · [React / TypeScript / CodeMirror 6](../../app/src) · [Quick Look](../../app/quicklook)

```sh
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
(cd app && npm test && npm run build)
python3 scripts/check-docs.py
python3 -B scripts/test_release_macos.py
scripts/test-quicklook.sh
```

<a id="faq"></a>

## FAQ

**Quick Look の使い方**　`target/release/bundle/macos/JSON Editor.app` を `/Applications` にコピーして一度起動します。Finder で 10 MiB 以下の JSON を選んでスペースキーを押します。編集するには Dock のアイコンにファイルをドラッグします。

## プロジェクトとライセンス

[開発に参加する](../../CONTRIBUTING.md) · [Roadmap](../../ROADMAP.md) · [Changelog](../../CHANGELOG.md) · [Security](../../SECURITY.md) · [PL · Instrukcja](../../docs/GUIDE.pl.md) · [PL · Funkcje i testy](../../SPEC.md)

[MIT](../../LICENSE) © 2026 stelmach-systems · [SchemaStore](../../app/src-tauri/schemas/README.md) · [Apache-2.0](../../app/src-tauri/schemas/LICENSE)
