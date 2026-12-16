; Non-elevated fixture. No registry writes or lifecycle scripts are run.
Unicode true
!include "LogicLib.nsh"
!include "KongStrokeRoute.nsh"
!ifndef DEST
  !error "Pass -DDEST=<absolute test exe path>"
!endif
!ifndef EXPECT_HOST_WORKER
  !error "Pass -DEXPECT_HOST_WORKER=Install.ps1 or Update.ps1"
!endif
Name "KongStroke routing fixture"
OutFile "${DEST}"
RequestExecutionLevel user
SilentInstall silent
AutoCloseWindow true
Var ArpMarker
Var ComMarker
Var Worker

!macro AssertRoute ARP COM EXPECT EXIT
  StrCpy $ArpMarker "${ARP}"
  StrCpy $ComMarker "${COM}"
  !insertmacro SelectKongStrokeWorker $ArpMarker $ComMarker $Worker
  ${If} $Worker != "${EXPECT}"
    SetErrorLevel ${EXIT}
    Quit
  ${EndIf}
!macroend

Section
  !insertmacro AssertRoute "" "" "Install.ps1" 11
  !insertmacro AssertRoute "10.5.18" "C:\Program Files\HongKongStrokeTrial\hk_stroke_tsf-10.5.18.dll" "Update.ps1" 12
  !insertmacro AssertRoute "10.5.18" "" "Update.ps1" 13
  !insertmacro AssertRoute "" "C:\Program Files\HongKongStrokeTrial\hk_stroke_tsf.dll" "Update.ps1" 14
  !insertmacro AssertRoute "invalid-or-newer" "" "Update.ps1" 15
  !insertmacro ReadKongStrokeWorker $Worker
  ${If} $Worker != "${EXPECT_HOST_WORKER}"
    SetErrorLevel 16
    Quit
  ${EndIf}
  SetErrorLevel 0
SectionEnd
