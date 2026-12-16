; Offline in-place updater for existing KongStroke installations.
Unicode true
!include "LogicLib.nsh"
!include "x64.nsh"
!include "MUI2.nsh"
!ifmacrondef MUI_PAGE_WELCOME
  !error "Modern UI 2 is required"
!endif
!ifndef PAYLOAD
  !error "Pass -DPAYLOAD=<verified release directory>"
!endif
!ifndef WORKERS
  !error "Pass -DWORKERS=<trial worker directory>"
!endif
!ifndef DEST
  !error "Pass -DDEST=<absolute output path>"
!endif
!define RELEASE "10.5.18"
!define MUI_ICON "../../assets/brand-v2/KongStroke.ico"
Name "港筆更新"
Caption "港筆更新精靈"
BrandingText "港筆 | 離線更新"
OutFile "${DEST}"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
CRCCheck force
ShowInstDetails show
VIProductVersion "${RELEASE}.0"
VIFileVersion "${RELEASE}.0"
VIAddVersionKey /LANG=1028 "ProductName" "港筆更新"
VIAddVersionKey /LANG=1028 "FileDescription" "港筆更新精靈"
VIAddVersionKey /LANG=1028 "ProductVersion" "${RELEASE}"
VIAddVersionKey /LANG=1028 "FileVersion" "${RELEASE}"
VIAddVersionKey /LANG=1028 "LegalCopyright" "KongStroke contributors"
Var Stage

!define MUI_WELCOMEPAGE_TITLE "更新港筆至 ${RELEASE}"
!define MUI_WELCOMEPAGE_TEXT "改善 Windows 搜尋及 Shift 切換，從開始功能表開啟港筆設定時不再顯示主控台。適用於已安裝港筆 10.5.9 或更新版本的電腦，保留現有設定。$\r$\n$\r$\n全程離線，不需先卸載或重新啟動 Windows。按「下一步」閱讀使用條款。"
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_HEADER_TEXT "使用條款及私隱"
!define MUI_PAGE_HEADER_SUBTEXT "請閱讀港筆的安裝條款及本機資料處理說明。"
!define MUI_LICENSEPAGE_TEXT_BOTTOM "如同意使用條款，請勾選下方方格，再按「下一步」。"
!define MUI_LICENSEPAGE_CHECKBOX
!define MUI_LICENSEPAGE_CHECKBOX_TEXT "我已閱讀並同意使用條款"
!insertmacro MUI_PAGE_LICENSE "Terms-zh-HK.txt"
Page custom ReadyPage
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "港筆已更新"
!define MUI_FINISHPAGE_TEXT "設定已保留，無需重新啟動 Windows。$\r$\n$\r$\n如果已開啟的程式仍使用舊版，請儲存工作，關閉並重新開啟該程式，再從工作列選擇港筆。"
!define MUI_FINISHPAGE_NOREBOOTSUPPORT
!define MUI_FINISHPAGE_BUTTON "完成"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_LANGUAGE "TradChinese"
MiscButtonText "上一步" "下一步" "取消" "關閉"
InstallButtonText "更新"

Function .onInit
  ${IfNot} ${IsNativeAMD64}
    MessageBox MB_OK|MB_ICONSTOP "只支援 Windows 11 x64。" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  StrCpy $Stage ""
FunctionEnd

Function ReadyPage
  !insertmacro MUI_HEADER_TEXT "準備更新" "按「更新」套用新版，不會重新安裝輸入法。"
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ${NSD_CreateLabel} 0 12u 100% 28u "安裝位置：$\r$\n$PROGRAMFILES64\HongKongStrokeTrial"
  Pop $0
  ${NSD_CreateLabel} 0 51u 100% 36u "現有鍵盤及預設輸入法會保留。"
  Pop $0
  nsDialogs::Show
FunctionEnd

Function CleanStage
  ${If} $Stage != ""
    SetOutPath "$WINDIR"
    Delete "$Stage\hk_stroke_tsf.dll"
    Delete "$Stage\Update.ps1"
    Delete "$Stage\UpdateCore.ps1"
    Delete "$Stage\TrialCommon.ps1"
    Delete "$Stage\Settings.ps1"
    Delete "$Stage\KongStrokeSettings.exe"
    Delete "$Stage\Uninstall.ps1"
    Delete "$Stage\README.md"
  Delete "$Stage\ProfileIcon.ps1"
  Delete "$Stage\ProfilePen.ico"
  Delete "$Stage\ProfileLight.ico"
    ; Non-recursive: preserve any recovery backups if a rollback was interrupted.
    RMDir "$Stage"
    StrCpy $Stage ""
  ${EndIf}
FunctionEnd
Function .onInstFailed
  Call CleanStage
FunctionEnd

Section "更新港筆"
  ; Never run elevated workers from a user-writable temporary directory.
  ClearErrors
  GetTempFileName $0 "$PROGRAMFILES64"
  ${If} ${Errors}
    SetErrorLevel 1
    Abort "無法建立更新暫存目錄。"
  ${EndIf}
  Delete "$0"
  ClearErrors
  CreateDirectory "$0"
  ${If} ${Errors}
    SetErrorLevel 1
    Abort "無法建立更新暫存目錄。"
  ${EndIf}
  StrCpy $Stage "$0"
  SetOutPath "$Stage"
  File "${PAYLOAD}/hk_stroke_tsf.dll"
  File "${PAYLOAD}/KongStrokeSettings.exe"
  File "${WORKERS}/Update.ps1"
  File "${WORKERS}/UpdateCore.ps1"
  File "${WORKERS}/TrialCommon.ps1"
  File "${WORKERS}/Settings.ps1"
  File "${WORKERS}/Uninstall.ps1"
  File "${WORKERS}/ProfileIcon.ps1"
  File "${WORKERS}/ProfilePen.ico"
  File "${WORKERS}/ProfileLight.ico"
  File /oname=README.md "README-Update.md"
  DetailPrint "正在更新港筆，保留輸入法設定…"
  nsExec::ExecToStack '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -STA -ExecutionPolicy Bypass -File "$Stage\Update.ps1" -Release ${RELEASE}'
  Pop $0
  Pop $1
  Call CleanStage
  ${If} $0 != 0
    DetailPrint "$1"
    MessageBox MB_OK|MB_ICONSTOP "未能完成港筆更新。請確認已裝有港筆 10.5.9 或更新版本，並用原安裝帳戶。$\r$\n$\r$\n$1" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  DetailPrint "已更新，不需重新啟動 Windows。"
SectionEnd
