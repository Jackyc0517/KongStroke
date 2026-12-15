# 港筆 KongStroke

離線的 Windows 11 粵語筆劃輸入法。鍵位 `UIOJKL`（可反轉成 `JKLUIO`），全碼選字，不依賴小狼毫、Rime 或 PIME。

- 原生 TSF 輸入法，Rust 實作，Windows 11 x64。
- 完全離線：不上傳輸入內容，不記錄按鍵或句子。
- 常用字學習（預設開啟）只在本機保存已上屏全碼單字的累計選字次數，可在設定內關閉或清除。

## 安裝

到 [Releases](https://github.com/Jackyc0517/KongStroke/releases/latest) 下載 `KongStroke-Setup-v10.5.15-Win11-x64.exe`（Windows 11 x64），執行後閱讀條款並按「安裝」。該頁同時列出兩個安裝檔的 SHA-256。安裝需要你自己的 Windows 管理員帳戶確認 UAC；如用其他帳戶安裝，之後必須用同一個帳戶更新或卸載。

安裝後在工作列輸入法選單選擇「港筆」，並從開始功能表開啟「港筆設定」。

已在使用 10.5.9 至 10.5.14 的用家可改用離線更新程式 `KongStroke-Update-v10.5.15-Win11-x64.exe`，不用先卸載，也不用重新啟動 Windows。

## 鍵位

| 鍵 | 筆劃 |
| --- | --- |
| `U` | 橫 |
| `I` | 豎 |
| `O` | 撇 |
| `J` | 點 |
| `K` | 折 |
| `L` | 萬用一筆 |

例如 `IKUI` 加空格輸入「中」。候選字以數字鍵 `1`–`9` 或方向鍵選擇；開啟 Num Lock 時，右側數字鍵 `1`–`9` 同樣選字。

## 設定

「港筆設定」可調整候選列外觀、毛玻璃材質、動畫、筆劃鍵位、中英文切換鍵、工作列港筆圖示，以及常用字學習。

- 中英文切換鍵預設關閉；可選單撳左 Shift、單撳右 Shift、左 Alt＋反引號。切換只在單撳再放手時生效。
- 工作列港筆圖示可選深藍鍵帽、淺色鍵帽或單字「筆」，與獨立的「中／英」模式指示分開。改動圖示需要管理員確認；Windows 未即時刷新時，請切換到另一個輸入法再切回港筆，或登出 Windows 再登入，無需重新啟動電腦。
- 取消勾選常用字學習只會停止統計並保留已記錄的字頻；「清除字頻」會刪除統計並同時停用學習。還原外觀預設不會改動這個選擇。

## 私隱

港筆沒有任何網絡功能，也沒有遙測。安裝時同意的條款只涵蓋本機資料處理。

常用字學習預設開啟：只保存單字與累計次數，不保存按鍵、句子、時間或應用程式名稱。密碼、唯讀及其他敏感欄位不會學習。

## 已知限制

- 只支援 Windows 11 x64。
- 部分遊戲或以 COM-less 方式載入 TSF 的應用程式（例如部分競技遊戲、Minecraft）可能無法使用港筆；港筆只註冊標準鍵盤類別，未註冊 COM-less 類別。
- Windows 工作列搜尋欄的 Shift 中英文切換仍待驗證。
- 未數碼簽署。第一次執行時 Windows SmartScreen 可能提示（「Windows 已保護你的電腦」→ 更多資訊 → 仍要執行）；請只從 [Releases](https://github.com/Jackyc0517/KongStroke/releases/latest) 下載，並以該頁公布的 SHA-256 核對檔案。

## 授權

本機程式碼以 MIT 授權發佈，見 `LICENSE`。字庫與字型沿用各自授權，見 `THIRD_PARTY_NOTICES.md`。

## 由原始碼編譯

需要 Rust（stable，Windows 目標為 `x86_64-pc-windows-gnu`）與 NSIS 3.x。

```sh
# 預覽程式庫（字典與候選排序）
cargo test --manifest-path Cargo.toml --lib

# TSF 輸入法
export RUSTFLAGS='-C linker=rust-lld -C link-self-contained=yes'
cargo build --manifest-path tsf/Cargo.toml --release --features trial --lib --bin trial-setup

# 安裝程式（NSIS）
makensis -WX -V3 \
  "-DPAYLOAD=<已驗證的 payload 目錄>" \
  "-DWORKERS=tsf/installer/trial" \
  "-DDEST=<輸出路徑>" \
  tsf/installer/wizard/HKStroke.nsi
```

編譯說明見 `tsf/installer/wizard/BUILD.md`。GitHub Actions 會在每次推送時執行同一組測試與編譯。

## 測試

`cargo test --manifest-path tsf/Cargo.toml --features trial --lib` 覆蓋字典、TSF 生命週期、候選選取、常用字學習與數字鍵選字。Windows 端的安裝、升級與卸載驗證腳本在 `tsf/installer/` 下，須在乾淨 Windows 11 環境或 Windows Sandbox 執行。