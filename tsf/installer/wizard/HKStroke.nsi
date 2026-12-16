; Builds the single-file Windows UI around the tested offline TSF lifecycle.
Unicode true
!include "LogicLib.nsh"
!include "x64.nsh"
!include "MUI2.nsh"
!include "KongStrokeRoute.nsh"

!ifndef PAYLOAD
  !error "Pass -DPAYLOAD=<absolute path to the verified trial artifact directory>"
!endif
!ifndef WORKERS
  !error "Pass -DWORKERS=<absolute path to the trial scripts>"
!endif
!ifndef DEST
  !error "Pass -DDEST=<absolute path to the output exe>"
!endif
!define RELEASE "10.5.22"
!define APP_BRAND_ICON "../../assets/brand-v2/KongStroke.ico"
!define MUI_ICON "${APP_BRAND_ICON}"
!define MUI_UNICON "${APP_BRAND_ICON}"
Name "港筆"
Caption "港筆安裝精靈"
UninstallCaption "港筆卸載精靈"
OutFile "${DEST}"
InstallDir "$PROGRAMFILES64\HongKongStrokeTrial"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
CRCCheck force
BrandingText "港筆 | Windows 11 x64"
ShowInstDetails show
ShowUninstDetails show
VIProductVersion "${RELEASE}.0"
VIFileVersion "${RELEASE}.0"
VIAddVersionKey /LANG=1028 "ProductName" "港筆"
VIAddVersionKey /LANG=1028 "FileDescription" "港筆安裝精靈"
VIAddVersionKey /LANG=1028 "ProductVersion" "${RELEASE}"
VIAddVersionKey /LANG=1028 "FileVersion" "${RELEASE}"
VIAddVersionKey /LANG=1028 "LegalCopyright" "KongStroke contributors"
Var Stage
Var RestartHint
Var Worker

!define MUI_WELCOMEPAGE_TITLE "歡迎使用港筆"
!define MUI_WELCOMEPAGE_TEXT "港筆是離線的粵語筆劃輸入法，鍵位 UIOJKL，可打全碼或打頭幾筆選字。$\r$\n$\r$\n本程式會自動選擇全新安裝或原地更新。全程離線：不上傳輸入內容，也不會取代現有鍵盤或預設輸入法。常用字學習只在本機記錄已上屏單字的選字次數，可隨時關閉或清除。$\r$\n$\r$\n按「下一步」繼續。"
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_HEADER_TEXT "使用條款及私隱"
!define MUI_PAGE_HEADER_SUBTEXT "請閱讀港筆的安裝條款及本機資料處理說明。"
!define MUI_LICENSEPAGE_TEXT_BOTTOM "如同意使用條款，請勾選下方方格，再按「下一步」。"
!define MUI_LICENSEPAGE_CHECKBOX
!define MUI_LICENSEPAGE_CHECKBOX_TEXT "我已閱讀並同意使用條款"
!insertmacro MUI_PAGE_LICENSE "Terms-zh-HK.txt"
Page custom ReadyPage
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "港筆已就緒"
!define MUI_FINISHPAGE_TEXT "在工作列右下角的輸入法選單選擇「港筆」。$\r$\n$\r$\n在開始功能表開啟「港筆設定」，可調整候選列及動畫。$\r$\n$\r$\n如剛更新而有程式仍使用舊版，請儲存工作後關閉及重開該程式。"
!define MUI_FINISHPAGE_BUTTON "完成"
!define MUI_FINISHPAGE_NOREBOOTSUPPORT
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "港筆已卸載"
!define MUI_FINISHPAGE_TEXT "港筆已從輸入法選單移除，原有鍵盤不受影響。$\r$\n$\r$\n$RestartHint"
!define MUI_FINISHPAGE_TEXT_REBOOT "港筆已從輸入法選單移除。請重新啟動電腦以清理仍在使用的檔案。選擇立即重啟前，請先儲存其他程式的工作。"
!define MUI_FINISHPAGE_TEXT_REBOOTNOW "立即重新啟動"
!define MUI_FINISHPAGE_TEXT_REBOOTLATER "稍後重新啟動"
!define MUI_FINISHPAGE_REBOOTLATER_DEFAULT
!define MUI_FINISHPAGE_BUTTON "完成"
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "TradChinese"

MiscButtonText "上一步" "下一步" "取消" "關閉"
InstallButtonText "開始"
UninstallButtonText "卸載"

!macro RequireX64
  ${IfNot} ${IsNativeAMD64}
    MessageBox MB_OK|MB_ICONSTOP "此套件只支援 Windows 11 x64。" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend
Function .onInit
  !insertmacro RequireX64
  StrCpy $Stage ""
  !insertmacro ReadKongStrokeWorker $Worker
FunctionEnd
Function un.onInit
  !insertmacro RequireX64
  StrCpy $INSTDIR "$PROGRAMFILES64\HongKongStrokeTrial"
FunctionEnd

Function ReadyPage
  ${If} $Worker == "Update.ps1"
    !insertmacro MUI_HEADER_TEXT "準備更新" "原地更新至 ${RELEASE}，設定會保留。"
  ${Else}
    !insertmacro MUI_HEADER_TEXT "準備安裝" "確認後即可將港筆加到 Windows。"
  ${EndIf}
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
    Delete "$Stage\trial-setup.exe"
    Delete "$Stage\Settings.ps1"
    Delete "$Stage\Settings.cmd"
    Delete "$Stage\KongStrokeSettings.exe"
    Delete "$Stage\SourceHanSansHC-Regular.otf"
    Delete "$Stage\OFL-SourceHanSans.txt"
    Delete "$Stage\TrialCommon.ps1"
    Delete "$Stage\Install.ps1"
    Delete "$Stage\Update.ps1"
    Delete "$Stage\UpdateCore.ps1"
    Delete "$Stage\Uninstall.ps1"
    Delete "$Stage\UninstallHKStroke.exe"
    Delete "$Stage\README.md"
    Delete "$Stage\KongStroke.ico"
    Delete "$Stage\ProfileIcon.ps1"
    Delete "$Stage\ProfilePen.ico"
    Delete "$Stage\ProfileLight.ico"

    RMDir "$Stage"
    StrCpy $Stage ""
  ${EndIf}
FunctionEnd
Function .onInstFailed
  Call CleanStage
FunctionEnd

Section "安裝或更新港筆"
  ; Do not silently switch the operation shown to the user if the state changed.
  !insertmacro ReadKongStrokeWorker $0
  ${If} $0 != $Worker
    MessageBox MB_OK|MB_ICONSTOP "港筆的安裝狀態已改變。請關閉並重新開啟此安裝程式。" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  StrCpy $INSTDIR "$PROGRAMFILES64\HongKongStrokeTrial"
  ; Stage in the ACL-protected native Program Files, not the user's writable Temp.
  ClearErrors
  GetTempFileName $0 "$PROGRAMFILES64"
  ${If} ${Errors}
    SetErrorLevel 1
    Abort "無法建立安裝暫存目錄。"
  ${EndIf}
  Delete "$0"
  ClearErrors
  CreateDirectory "$0"
  ${If} ${Errors}
    SetErrorLevel 1
    Abort "無法建立安裝暫存目錄。"
  ${EndIf}
  StrCpy $Stage "$0"
  SetOutPath "$Stage"
  File "${PAYLOAD}/hk_stroke_tsf.dll"
  File "${PAYLOAD}/trial-setup.exe"
  File "${PAYLOAD}/Settings.ps1"
  File "${PAYLOAD}/Settings.cmd"
  File "${PAYLOAD}/KongStrokeSettings.exe"
  File "${PAYLOAD}/SourceHanSansHC-Regular.otf"
  File "${PAYLOAD}/OFL-SourceHanSans.txt"
  File "${WORKERS}/TrialCommon.ps1"
  File "${WORKERS}/Install.ps1"
  File "${WORKERS}/Update.ps1"
  File "${WORKERS}/UpdateCore.ps1"
  File "${WORKERS}/Uninstall.ps1"
  File "${WORKERS}/ProfileIcon.ps1"
  File "${WORKERS}/ProfilePen.ico"
  File "${WORKERS}/ProfileLight.ico"
  File "${APP_BRAND_ICON}"
  File /oname=README.md "README-Wizard.md"
  ${If} $Worker == "Update.ps1"
    DetailPrint "正在更新港筆，保留輸入法設定…"
    nsExec::ExecToStack '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -STA -ExecutionPolicy Bypass -File "$Stage\Update.ps1" -Release ${RELEASE}'
  ${Else}
    ClearErrors
    WriteUninstaller "$Stage\UninstallHKStroke.exe"
    ${If} ${Errors}
      SetErrorLevel 1
      Abort "無法建立卸載程式。"
    ${EndIf}
    DetailPrint "正在註冊輸入法及設定捷徑…"
    nsExec::ExecToStack '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -STA -ExecutionPolicy Bypass -File "$Stage\Install.ps1" -NoPrompt -Wizard'
  ${EndIf}
  Pop $0
  Pop $1
  Call CleanStage
  ${If} $0 != 0
    ${If} $0 == 3010
      MessageBox MB_OK|MB_ICONEXCLAMATION "舊版已移除，但 Windows 尚未清理使用中的港筆檔案。請重新啟動電腦後，再開啟本安裝程式。" /SD IDOK
      SetErrorLevel 3010
      Abort
    ${EndIf}
    DetailPrint "$1"
    MessageBox MB_OK|MB_ICONSTOP "未能完成安裝或更新。請使用原本安裝港筆的 Windows 帳戶，並查看下列錯誤。$\r$\n$\r$\n$1" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  DetailPrint "港筆已就緒。"
SectionEnd

Section "Uninstall"
  SetOutPath "$WINDIR"
  DetailPrint "正在移除輸入法及設定…"
  nsExec::ExecToStack '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -STA -ExecutionPolicy Bypass -File "$PROGRAMFILES64\HongKongStrokeTrial\Uninstall.ps1" -NoPrompt -Wizard'
  Pop $0
  Pop $1
  ${If} $0 == 3010
    SetRebootFlag true
    StrCpy $RestartHint "請重新啟動電腦，以清理仍在使用的港筆檔案。"
    DetailPrint "$RestartHint"
    IfSilent 0 +2
    SetErrorLevel 3010
  ${ElseIf} $0 != 0
    DetailPrint "$1"
    MessageBox MB_OK|MB_ICONSTOP "無法卸載港筆。請用原本安裝的 Windows 帳戶。$\r$\n$\r$\n$1" /SD IDOK
    SetErrorLevel 1
    Abort
  ${Else}
    StrCpy $RestartHint "不需要重新啟動。"
  ${EndIf}
SectionEnd
