# mknkDesktopCats 自動更新の実装計画

[設計書](../specs/2026-12-25-auto-update-design.md) に従い、既存の Rust と Windows 標準 API で実装する。製品は Windows x64 の単体 EXE。画像の取り込み・保存形式・保存先・自動起動キーを維持する。

## 重点確認

版の桁上がり、互換形式の変更、署名や本体の改変、終了と通信の競合、保存済みの猫を含むフォルダーでの更新を検査する。

### Task 1 — 更新情報

- [x] `source/tests` に、2.9.9 と 2.10.0 の順序、未知の形式、署名破損と本体の不一致を拒否するテストを書き、失敗を確認する。
- [x] `source/src/rust/desktop/update.rs` で版と互換形式を解析し、Windows CNG で署名とハッシュを検証する。`source/tools/sign-update.ps1` で検証済みの配布 EXE に対応する `update.txt` を生成する。
- [x] `cargo test --locked --release --lib` と Windows API テストを通す。

### Task 2 — 自動取得と終了時の更新

- [x] テスト用のフォルダーで、旧版の維持、更新を止めた場合、入れ替え成功時に画像と設定が不変であることを確認する。
- [x] `desktop/update` に WinHTTP とファイル操作を分離する。`startup.rs`、`menu.rs`、`windows.rs` から起動・停止・終了を接続する。確認は起動時と24時間ごと。終了時に通信を待たない。
- [x] `cargo test --locked --release --lib --features native -- native::` と実際に起動中のテスト用 EXE で検証する。

### Task 3 — Windows 版の配布確認

- [ ] `source/VERSION` を 2.3.0 に更新し、`tools/release-files.txt`、メニューとインポートの検査、使い方と発行手順を更新する。
- [ ] `bash build.sh` と `bash tests/run_tests.sh` を実行し、`cargo run --locked --release -- preview` と `package` でプレビューと ZIP を作る。署名と配布物の一致を確認する。
