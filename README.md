# nJSON-Viewer

JSONをツリー形式で閲覧し、検索、差分比較、統計、数値集計を行うRust製デスクトップアプリです。

## スクリーンショット

![Windows版 nJSON-ViewerでサンプルJSONをツリー表示した画面](assets/screenshot-windows.jpg)

## 主な機能

- クリック、ドラッグ＆ドロップ、クリップボードからのJSON入力
- 折りたたみ可能なツリー表示
- JSONテキストの行番号付き編集と再解析
- キー名・値の検索
- 2つのJSONの追加・削除・変更比較
- 差分の種類別絞り込みと概要コピー
- データ型別件数、キー出現件数の表示
- 配列内の数値項目の合計、平均、最小、最大、件数
- UTF-8、UTF-8 BOM、UTF-16対応
- コメント・末尾カンマ付きJSONの警告付き読み込み
- OSの表示言語に合わせた日本語・英語表示
- OS設定に自動連動するライト／ダークテーマ
- Windows／macOSに応じたショートカット案内
- フラットデザインのアプリアイコン

## 画面と操作

- 起動時および最小ウィンドウサイズ：760×520px
- 上部メニュー：JSON表示、差分比較、集計・統計
- メニューの左端と各メニュー間に8pxの余白
- 設定画面はなく、テーマ変更はOS設定へ常に追従
- 起動時にOSの表示言語を確認し、日本語環境では日本語、それ以外では英語で表示

## JSONを開く

- 初期画面をクリック：ファイル選択
- JSONファイルを画面へドロップ：ファイル読み込み
- Windowsでは`Ctrl+V`：クリップボードのJSONを貼り付け
- Windowsでは`Ctrl+O`：ファイル選択
- macOSでは`Command+V`、`Command+O`を使用

読み込み後は「入力内容を編集」からJSONテキストを編集し、再解析できます。

## 差分比較

1. 左右の受け入れエリアへJSONを入力します。
2. クリック、ファイルドロップ、`Ctrl+V`（macOSでは`Command+V`）を利用できます。
3. 左右が揃うと自動的に比較結果へ移動します。
4. 「すべて」「追加」「削除」「変更」で結果を絞り込めます。

## 開発環境で起動

```powershell
cargo run
```

## テスト

```powershell
cargo test
```

## Windowsリリースビルド

```powershell
cargo build --release
New-Item -ItemType Directory -Force .\dist
Copy-Item .\target\release\njson-viewer.exe '.\dist\nJSON-Viewer.exe' -Force
```

正式な配布ファイル名は`nJSON-Viewer.exe`です。
アプリアイコンはウィンドウと実行ファイルへ自動的に埋め込まれます。

## macOSリリースビルド

macOS上でXcode Command Line ToolsとRustを準備します。

```bash
xcode-select --install
rustup update
cargo install cargo-bundle
```

現在使用しているMac向けの`.app`を作成します。

```bash
cargo bundle --release --format osx
```

完成した`nJSON-Viewer.app`は`target/release/bundle/osx/`へ出力されます。
アプリアイコンも自動的に組み込まれます。

Apple SiliconとIntelの両方に対応するUniversal Binary版を作る場合は、両ターゲットを追加してからビルドします。

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo bundle --release --format osx \
  --target aarch64-apple-darwin \
  --target x86_64-apple-darwin
```

macOS版はmacOS上でビルドしてください。配布時には用途に応じてコード署名と公証が別途必要です。

## アイコン素材

- 共通PNG：`assets/app-icon-flat-1024.png`
- Windows ICO：`assets/app-icon.ico`
- macOS用各解像度PNG：`assets/macos/`

## 技術構成

- Rust
- `eframe/egui`
- `serde_json`
- `json-strip-comments`
- `encoding_rs`

詳細仕様は[SPEC.md](SPEC.md)を参照してください。
