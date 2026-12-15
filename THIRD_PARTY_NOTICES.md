# 第三方資料與授權

港筆的本機程式碼以 MIT 授權發佈（見 `LICENSE`）。下列第三方資料沿用各自授權，**不**因 MIT 而改變。

## 字庫

Conway／@yawnoc 的 [Conway Stroke Data](https://github.com/stroke-input/stroke-input-data/tree/9cc6aab87b41a7ffe81734520f2ae01a0fc898dc)：

| 檔案 | 授權 |
| --- | --- |
| `data/sequence-characters.txt` | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| `data/ranking-traditional.txt` | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) |
| `data/characters-simplified.txt` | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) |

原始檔未修改。港筆在輸入時消除重複、過濾簡體專用字，並對部分粵字調整排序；排序調整屬本專案的行為，不改變原始檔案。

使用 CC BY 4.0 的 `sequence-characters.txt` 時，必須保留以上作者與來源出處。

## 字型

Adobe [Source Han Sans HC](https://github.com/adobe-fonts/source-han-sans) Regular 2.005：未修改，授權見 `tsf/assets/fonts/OFL-SourceHanSans.txt`。港筆只在自己的安裝資料夾內使用該字型預覽候選字，不會安裝到 Windows 系統字庫。

## 圖示

港筆圖示、深藍鍵帽、淺色鍵帽及單字「筆」為本專案 artwork，隨 MIT 授權發佈。生成工具見 `tsf/installer/wizard/make-brand-icons.py`。
