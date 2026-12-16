; The routing decision never authorizes the operation. The selected native
; PowerShell worker independently validates the actual install and account.
!macro SelectKongStrokeWorker ARP COM OUT
  StrCpy ${OUT} "Install.ps1"
  ${If} ${ARP} != ""
  ${OrIf} ${COM} != ""
    StrCpy ${OUT} "Update.ps1"
  ${EndIf}
!macroend

!macro ReadKongStrokeWorker OUT
  Push $R8
  Push $R9
  SetRegView 64
  ReadRegStr $R8 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\HongKongStrokeTrial" "DisplayVersion"
  ReadRegStr $R9 HKLM "SOFTWARE\Classes\CLSID\{2EDC4144-84A4-471B-AFB8-126EB0D4518B}\InprocServer32" ""
  !insertmacro SelectKongStrokeWorker $R8 $R9 ${OUT}
  Pop $R9
  Pop $R8
  ClearErrors
!macroend
