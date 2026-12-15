# 港筆 KongStroke 10.5.15｜Windows 11 x64

港筆是離線的粵語筆劃輸入法，鍵位 `UIOJKL`（可反轉成 `JKLUIO`），全碼選字，不需要小狼毫、Rime 或 PIME。整個安裝與使用過程都在本機完成，沒有任何上傳或遙測。

安裝精靈未作數碼簽署。請只使用你信任的原始檔案，並以 SHA-256 核對下載檔；安裝需要你自己的 Windows 管理員帳戶確認 UAC。

## 安裝與移除

- 全新安裝：`KongStroke-Setup-v10.5.15-Win11-x64.exe`。如已安裝舊版港筆，須先卸載；若有檔案等候清理，須先重新啟動電腦。卸載會清除舊版偏好，包括切換鍵。
- 升級：已安裝 10.5.9 至 10.5.14 的電腦可執行 `KongStroke-Update-v10.5.15-Win11-x64.exe`，不用先卸載，也不用重新啟動 Windows。
- 更新與卸載都要用安裝港筆時的同一個 Windows 帳戶。
- 卸載：在「設定 → 應用程式 → 已安裝的應用程式」搜尋「港筆 (KongStroke)」並選擇卸載。若仍有港筆檔案被使用，完成頁提供「立即重新啟動」或「稍後重新啟動」，預設稍後；沒有待清理檔案則不要求重啟。

安裝位置：`%ProgramFiles%\HongKongStrokeTrial`。

## 輸入

- 工作列的中英模式按鈕跟隨模式顯示「中」或「英」，點擊即可切換。「工作列港筆圖示」是另一個設定，只改港筆標誌（深藍鍵帽、淺色鍵帽或單字「筆」），不會取代「中／英」。更改圖示需要管理員確認；Windows 未即時刷新時，請先切換到另一個輸入法再切回港筆，或儲存工作後登出 Windows 再登入，無需重新啟動電腦。
- 「筆劃鍵位」可設成標準 `UIOJKL`（預設）或反轉 `JKLUIO`。各鍵依次為橫、豎、撇、點、折、萬用一筆；標準 `IKUI` 或反轉 `KIJK` 加空格可輸入「中」。
- 「中英文切換鍵」可選關閉（預設）、單撳左 Shift、單撳右 Shift、左 Alt＋反引號。Shift 單撳後放開才切換；Shift 加字母不應切換。英文模式原樣輸入；中文模式會轉換常用標點，具備候選字時按中文標點可確認該頁第一個候選，再加標點。目前模式屬於 Windows 啟用的輸入法實例，新實例從中文開始。
- 候選字用數字鍵 `1`–`9` 或方向鍵選擇。開啟 Num Lock 時，右側數字鍵 `1`–`9` 同樣可以選字；沒有對應候選字或處於英文模式時，數字鍵交回原來的程式。
- 從「港筆設定 → 背景」勾選「啟用毛玻璃」，選「柔霧」或「通透」再按「儲存」。毛玻璃預設關閉；Windows 停用透明效果、高對比或無法啟用模糊時使用實色。

## 常用字學習與私隱

常用字學習預設開啟：只在本機保存已選定並成功上屏的全碼單字和累計選字次數，用來把常用字排前。這些次數可能反映你曾使用哪些單字。港筆不保存原始按鍵、完整句子、時間或應用程式名稱，也不會上傳；密碼、唯讀及其他敏感欄位不會學習。

- 取消勾選「依照選字次數排序」只會停止統計，已記錄的字頻會保留。
- 按「清除字頻」會刪除統計並同時停用學習，此操作不能還原。
- 還原外觀預設不會改動常用字學習的選擇。

## 已知限制

- 只支援 Windows 11 x64。
- 部分以 COM-less 方式載入 TSF 的應用程式（例如部分競技遊戲、Minecraft）可能無法使用港筆；港筆只註冊標準鍵盤類別。
- Windows 工作列搜尋欄的 Shift 中英文切換仍待驗證。

## 第三方資料

- Conway／@yawnoc 的 [Conway Stroke Data](https://github.com/stroke-input/stroke-input-data/tree/9cc6aab87b41a7ffe81734520f2ae01a0fc898dc)：`sequence-characters.txt` 採用 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)；`ranking-traditional.txt` 和 `characters-simplified.txt` 採用 [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/)。原始檔未改；輸入法過濾簡體專用字、除重並優先排列部分粵字。
- Adobe [Source Han Sans HC Regular 2.005](https://github.com/adobe-fonts/source-han-sans)：未修改；授權及著作權聲明見 `OFL-SourceHanSans.txt`。不會安裝到 Windows 系統字庫。

外觀偏好與常用字統計只存在本機；沒有輸入記錄、上傳或網絡相依。
