; 앱 이름이 바뀌기 전의 설치본에서 올라오는 업데이트 (TNG-5535): 제품 이름이 달라 새 폴더에 깔리고, 업데이트로 불린 설치 프로그램은 바로 가기를 만들지 않는다.
; 옛 설치본이 있으면 첫 설치처럼 바로 가기를 만들고, 다 깐 뒤 옛 설치본을 조용히 지운다. 사용자 자료(~/.tting)는 설치 폴더 밖에 있다.
!define OLD_APP_UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ttingOS" ; keep-legacy-name

Var OldAppUninstaller

!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $OldAppUninstaller HKCU "${OLD_APP_UNINSTALL_KEY}" "UninstallString"
  ClearErrors
  ${If} $OldAppUninstaller != ""
    StrCpy $UpdateMode 0
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $OldAppUninstaller != ""
    ExecWait '$OldAppUninstaller /S'
  ${EndIf}
!macroend
