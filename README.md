# 港筆 KongStroke

**一個俾 Windows 11 用嘅離線粵語筆劃輸入法 —— 為咗用咗好多年電話筆劃輸入法嘅人而做。**

鍵位 `UIOJKL`（可以反轉做 `JKLUIO`），全碼選字，唔使裝小狼毫、Rime 或者 PIME。裝完就用得，唔使再學第二套打法。

## 打字嗰陣係咩樣？

撳筆劃嗰陣，候選字會喺下面排開。見到想打嘅字，撳對應嘅數字就得。

**深色**

![港筆實際打字畫面：深色候選列](docs/screenshots/typing-dark.png)

**淺色**

![港筆實際打字畫面：淺色候選列](docs/screenshots/typing-light.png)

## 點解會整呢個？

因為 Windows 一直冇一個**好用又好睇**嘅筆劃輸入法。

內置嗰個又舊又唔順手；出面有嘅通常要你裝埋成個輸入法引擎先用到。對於用咗十幾年電話筆劃輸入法、手勢已經入晒血嘅人嚟講，轉去倉頡或者拼音基本上等於重新學過。

所以港筆嘅目標好簡單：**你照舊咁打，喺 Windows 一樣打到字，而且打得舒服。**

## 呢個軟件主要由 AI 寫

講清楚先：港筆嘅程式碼（Rust + Windows 原生 TSF 輸入法框架）**主要由 AI 編寫**，由開發者一路決定功能、喺真機上面試、回報問題同驗收。

AI 寫嘅嘢唔會自動啱，所以呢個項目有自動測試（Rust 單元測試、TSF 測試、打包後嘅 smoke test），GitHub Actions 每次推送都會跑一次，另外仲喺真實 Windows 11 上面做過全新安裝同卸載驗證。

見到有咩唔妥，開個 issue 講聲，唔使客氣。

## 適合邊啲人？

- 用咗好多年**電話筆劃輸入法**，唔想再學倉頡／拼音
- 想要**全碼選字**：打齊個字就揀到，唔使靠聯想或者詞組預測
- 唔想為咗一個輸入法而裝成個引擎
- 在意私隱：唔想有人記住你打過咩字

## 安裝

去 [Releases](https://github.com/Jackyc0517/KongStroke/releases/latest) 下載 `KongStroke-Setup-v10.5.15-Win11-x64.exe`（Windows 11 x64），撳兩下開啟，睇完條款就按「安裝」。嗰版頁面同時有兩個安裝檔嘅 SHA-256。

安裝要你自己個 Windows 管理員帳戶確認 UAC。如果你用第二個帳戶裝，之後更新同卸載都要用返同一個帳戶。

已經裝緊 10.5.9 至 10.5.14 嘅話，可以直接用 `KongStroke-Update-v10.5.15-Win11-x64.exe` 升級，唔使先卸載，亦唔使重新開機。

裝完喺工作列右下角揀「港筆」，設定就喺開始功能表入面（搵「港筆設定」）。

## 鍵位

| 鍵 | 筆劃 |
| --- | --- |
| `U` | 橫 |
| `I` | 豎 |
| `O` | 撇 |
| `J` | 點 |
| `K` | 折 |
| `L` | 萬用一筆（唔肯定嗰筆就用佢） |

例如 `IKUI` 加空格就打到「中」。候選字用數字鍵 `1`–`9` 或者方向鍵揀；開著 Num Lock 嘅話，右邊嗰排數字鍵一樣揀到。

唔習慣 `UIOJKL` 嘅話，可以喺設定度反轉做 `JKLUIO`。

## 設定

「港筆設定」可以改候選列嘅樣、毛玻璃效果、動畫、筆劃鍵位、中英文切換鍵、工作列圖示同常用字學習。

- **中英文切換鍵**：預設閂咗。可以揀單撳左 Shift、單撳右 Shift，或者左 Alt＋反引號。要單撳完放手先會切換，唔會影響你打大階。
- **工作列圖示**：可以揀深藍鍵帽、淺色鍵帽，或者單字「筆」。呢個同「中／英」模式顯示係分開嘅兩樣嘢。改圖示要管理員確認；如果 Windows 冇即刻更新，試吓切去第二個輸入法再切返，或者登出 Windows 再登入就得，唔使開機。
- **常用字學習**：取消勾選只會停止統計，之前記低嘅字頻會保留；「清除字頻」就會刪走統計兼閂咗學習。還原外觀預設唔會郁到呢個選擇。

## 私隱

港筆冇任何上網功能，亦冇遙測。

常用字學習**預設開啟**：只會喺你部機保存「邊啲單字你揀過、揀咗幾多次」，用嚟將你常用嘅字排前啲。佢唔會保存你打過嘅按鍵、成句嘢、時間或者用緊邊個程式；密碼欄、唯讀欄位呢啲敏感地方亦唔會學。

唔想用可以隨時閂咗佢，或者一次過清走。

## 已知限制

- 只支援 Windows 11 x64。
- 有啲遊戲（尤其係用 COM-less 方式載入輸入法嗰啲，例如部分競技遊戲、Minecraft）可能用唔到港筆。
- Windows 工作列搜尋欄入面用 Shift 切換中英文，仲未驗證得實。
- **未數碼簽署**。第一次開嘅時候 Windows SmartScreen 會彈「Windows 已保護你的電腦」→ 撳「更多資訊」→「仍要執行」。請只喺 [Releases](https://github.com/Jackyc0517/KongStroke/releases/latest) 下載，並核對 SHA-256。

## 致謝

呢個項目企喺好多前人嘅肩膀上面：

- **[小狼毫 Weasel](https://github.com/rime/weasel)** —— 讀咗佢嘅 TSF 註冊、按鍵處理同設定做法，學到好多（不過港筆唔依賴佢）。
- **[Rime 筆畫方案](https://github.com/rime/rime-stroke)** —— 字頻排序嘅概念參考。
- **Apple 廣東話筆劃** —— 鍵位同操作手感係朝住佢嘅方向做（最後因為用家習慣而定咗 `UIOJKL`）。
- **六碼筆畫輸入法（PIME）** —— 用家部機裝過，對照過佢嘅做法。
- **電話筆劃輸入法** —— 呢個項目真正嘅設計目標：唔好改你十幾年嚟嘅手勢。
- **[Conway Stroke Data](https://github.com/stroke-input/stroke-input-data)**（Conway／@yawnoc）—— 字庫資料。
- **[Source Han Sans HC](https://github.com/adobe-fonts/source-han-sans)**（Adobe）—— 候選字預覽用嘅字型。
- **Microsoft** —— [Text Services Framework](https://learn.microsoft.com/en-us/windows/win32/tsf/text-services-framework) 文件。

誰做過啲咩，睇 [`CONTRIBUTORS.md`](CONTRIBUTORS.md)。字庫同字型嘅授權詳情，睇 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。

## 授權

本機程式碼用 MIT 授權，睇 [`LICENSE`](LICENSE)。字庫同字型沿用各自嘅授權（Conway Stroke Data：CC BY 4.0／CC0 1.0；Source Han Sans：SIL OFL 1.1），唔會因為 MIT 而改變。

## 由原始碼編譯

要 Rust（stable，Windows 目標 `x86_64-pc-windows-gnu`）同 NSIS 3.x。

```sh
# 預覽程式庫（字典同候選排序）
cargo test --manifest-path Cargo.toml --lib

# TSF 輸入法
export RUSTFLAGS='-C linker=rust-lld -C link-self-contained=yes'
cargo build --manifest-path tsf/Cargo.toml --release --features trial --lib --bin trial-setup

# 安裝程式（NSIS）
makensis -WX -V3 \
  "-DPAYLOAD=<已驗證嘅 payload 目錄>" \
  "-DWORKERS=tsf/installer/trial" \
  "-DDEST=<輸出路徑>" \
  tsf/installer/wizard/HKStroke.nsi
```

詳細步驟睇 [`tsf/installer/wizard/BUILD.md`](tsf/installer/wizard/BUILD.md)。GitHub Actions 每次推送都會跑同一組測試同編譯。

## 測試

`cargo test --manifest-path tsf/Cargo.toml --features trial --lib` 覆蓋字典、TSF 生命週期、候選選取、常用字學習同數字鍵選字。Windows 上面嘅安裝、升級同卸載驗證腳本喺 `tsf/installer/` 入面，要喺乾淨嘅 Windows 11 環境或者 Windows Sandbox 跑。
