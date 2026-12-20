; 장문집 (JangmunZip) NSIS 설치 스크립트 초안
; ---------------------------------------------------------------
; 원칙 (STATE.md / registry_plan.rs SSOT 준수)
;   - 사용자 단위 설치: 관리자 권한 없음, HKCU에만 기록
;   - 기본 앱 강제 지정 없음 (UserChoice 미접촉, OpenWithProgids 후보만)
;   - 우클릭 verb·ProgID·확장자 등록은 crates/jangmunzip-shell의
;     registry_plan::plan_register / plan_unregister와 1:1 대응
;   - 포터블 EXE가 주력, 설치판은 보조 (README.md 참조)
;
; 빌드 예:
;   makensis /DVERSION=0.1.1 /DAPP_EXE=..\..\target\release\jangmunzip.exe jangmunzip.nsi
; ---------------------------------------------------------------

Unicode True

!include "MUI2.nsh"
!include "LogicLib.nsh"

; ---- 빌드 시 주입 가능한 값 ------------------------------------
!ifndef VERSION
  !define VERSION "0.1.1"
!endif
!ifndef APP_EXE
  ; 저장소 루트 기준 release 산출물 (CI windows 잡과 동일 경로)
  !define APP_EXE "..\..\target\release\jangmunzip.exe"
!endif
!ifndef APP_ICON
  ; .ico는 바이너리라 저장소에 없음. tools/make-icon.py로 생성 (CI와 동일)
  !define APP_ICON "..\..\crates\jangmunzip-app\assets\jangmunzip.ico"
!endif
!ifndef LICENSE_FILE
  !define LICENSE_FILE "..\..\LICENSE"
!endif
!ifndef NOTICES_FILE
  !define NOTICES_FILE "..\..\THIRD_PARTY_NOTICES.md"
!endif

!define APP_NAME "장문집"
!define APP_NAME_EN "JangmunZip"
!define PUBLISHER "Jangmunin"
!define APP_URL "https://github.com/sik8h/jangmunzip"
!define EXE_NAME "jangmunzip.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME_EN}"
!define CLASSES "Software\Classes"
!define PROG_ID "JangmunZip.Archive"

Name "${APP_NAME} (${APP_NAME_EN}) ${VERSION}"
OutFile "JangmunZip-${VERSION}-setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME_EN}"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "${APP_NAME} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME_EN}"
VIAddVersionKey "FileDescription" "${APP_NAME} 설치 프로그램"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 sik8h (MIT)"

!ifdef APP_ICON
  !define MUI_ICON "${APP_ICON}"
  !define MUI_UNICON "${APP_ICON}"
!endif
!define MUI_ABORTWARNING

; ---- 페이지 ------------------------------------------------------
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${LICENSE_FILE}"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE_NAME}"
!define MUI_FINISHPAGE_RUN_TEXT "장문집 실행"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "Korean"
!insertmacro MUI_LANGUAGE "English"

; ---- 설치 전 점검: 실행 중이면 안내 후 중단 ----------------------
Function .onInit
  ; 같은 버전/상위 버전이 이미 있으면 설치 위치를 승계한다 (InstallDirRegKey).
  ; 실행 중인 장문집이 파일을 잠그면 덮어쓰기가 실패하므로 먼저 확인한다.
  nsExec::ExecToStack 'tasklist /FI "IMAGENAME eq ${EXE_NAME}" /NH'
  Pop $0
  Pop $1
  ${If} $1 != ""
    StrCpy $2 $1 15
    ${If} $2 == "jangmunzip.exe"
      MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION \
        "장문집이 실행 중입니다. 종료한 뒤 계속해 주세요.$\n$\n확인을 누르면 설치를 계속합니다." \
        /SD IDOK IDCANCEL abort_install
    ${EndIf}
  ${EndIf}
  Return
  abort_install:
    Abort
FunctionEnd

; ---- 본체 --------------------------------------------------------
Section "장문집 본체 (필수)" SecCore
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "/oname=${EXE_NAME}" "${APP_EXE}"
  File "${LICENSE_FILE}"
  File "${NOTICES_FILE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; 프로그램 추가/제거 항목 (HKCU)
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME} (${APP_NAME_EN})"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${EXE_NAME},0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ; EstimatedSize는 KB 단위. v0.1.0 Windows EXE 실측 8,203,264바이트
  ; (약 8,011KB) + 제거 프로그램·고지 문서 여유를 더한 값. 버전마다 재확인.
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" 8200

  ; 시작 메뉴 바로가기
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${EXE_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME} 제거.lnk" "$INSTDIR\uninstall.exe"
SectionEnd

; ---- 탐색기 연동 (registry_plan::plan_register 대응) -------------
; verb 명령은 registry_plan::shell_command와 동일 형식:
;   "<exe>" --compress "%1" / --open "%V" / --open "%1" / --extract-smart "%1"
Section "탐색기 우클릭 메뉴·파일 연결" SecShell
  ; 1) 파일·폴더 우클릭 "장문집으로 압축하기"
  WriteRegStr HKCU "${CLASSES}\*\shell\JangmunZip.Compress" "" "장문집으로 압축하기"
  WriteRegStr HKCU "${CLASSES}\*\shell\JangmunZip.Compress" "Icon" "$INSTDIR\${EXE_NAME},0"
  WriteRegStr HKCU "${CLASSES}\*\shell\JangmunZip.Compress" "MultiSelectModel" "Player"
  WriteRegStr HKCU "${CLASSES}\*\shell\JangmunZip.Compress\command" "" '"$INSTDIR\${EXE_NAME}" --compress "%1"'

  WriteRegStr HKCU "${CLASSES}\Directory\shell\JangmunZip.Compress" "" "장문집으로 압축하기"
  WriteRegStr HKCU "${CLASSES}\Directory\shell\JangmunZip.Compress" "Icon" "$INSTDIR\${EXE_NAME},0"
  WriteRegStr HKCU "${CLASSES}\Directory\shell\JangmunZip.Compress" "MultiSelectModel" "Player"
  WriteRegStr HKCU "${CLASSES}\Directory\shell\JangmunZip.Compress\command" "" '"$INSTDIR\${EXE_NAME}" --compress "%1"'

  ; 2) 폴더 빈 곳 우클릭 "장문집 열기"
  WriteRegStr HKCU "${CLASSES}\Directory\Background\shell\JangmunZip.Open" "" "장문집 열기"
  WriteRegStr HKCU "${CLASSES}\Directory\Background\shell\JangmunZip.Open" "Icon" "$INSTDIR\${EXE_NAME},0"
  WriteRegStr HKCU "${CLASSES}\Directory\Background\shell\JangmunZip.Open\command" "" '"$INSTDIR\${EXE_NAME}" --open "%V"'

  ; 3) ProgID 본체 + 아이콘 (아이콘 인덱스 1 = 압축 파일 아이콘)
  WriteRegStr HKCU "${CLASSES}\${PROG_ID}" "" "압축 파일 (장문집)"
  WriteRegStr HKCU "${CLASSES}\${PROG_ID}\DefaultIcon" "" "$INSTDIR\${EXE_NAME},1"

  ; 4) ProgID verb: 열기, 알아서 풀기
  WriteRegStr HKCU "${CLASSES}\${PROG_ID}\shell\open" "" "장문집 열기"
  WriteRegStr HKCU "${CLASSES}\${PROG_ID}\shell\open\command" "" '"$INSTDIR\${EXE_NAME}" --open "%1"'
  WriteRegStr HKCU "${CLASSES}\${PROG_ID}\shell\extract-smart" "" "알아서 풀기"
  WriteRegStr HKCU "${CLASSES}\${PROG_ID}\shell\extract-smart" "Icon" "$INSTDIR\${EXE_NAME},0"
  WriteRegStr HKCU "${CLASSES}\${PROG_ID}\shell\extract-smart\command" "" '"$INSTDIR\${EXE_NAME}" --extract-smart "%1"'

  ; 5) 확장자별 OpenWithProgids 후보 (ARCHIVE_EXTENSIONS 12종, 기본 앱 강제 아님)
  WriteRegStr HKCU "${CLASSES}\.zip\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "${CLASSES}\.7z\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "${CLASSES}\.rar\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "${CLASSES}\.tar\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "${CLASSES}\.gz\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "${CLASSES}\.tgz\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "${CLASSES}\.xz\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "${CLASSES}\.bz2\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "${CLASSES}\.zst\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "${CLASSES}\.iso\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "${CLASSES}\.alz\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "${CLASSES}\.egg\OpenWithProgids" "${PROG_ID}" ""

  ; 6) Windows 설정 > 기본 앱 목록 등록 (Capabilities, 기본 앱 강제 아님)
  WriteRegStr HKCU "Software\JangmunZip\Capabilities" "ApplicationName" "장문집"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities" "ApplicationDescription" "광고 없이 가벼운 압축 프로그램"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities" "ApplicationIcon" "$INSTDIR\${EXE_NAME},0"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".zip" "${PROG_ID}"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".7z" "${PROG_ID}"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".rar" "${PROG_ID}"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".tar" "${PROG_ID}"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".gz" "${PROG_ID}"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".tgz" "${PROG_ID}"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".xz" "${PROG_ID}"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".bz2" "${PROG_ID}"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".zst" "${PROG_ID}"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".iso" "${PROG_ID}"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".alz" "${PROG_ID}"
  WriteRegStr HKCU "Software\JangmunZip\Capabilities\FileAssociations" ".egg" "${PROG_ID}"
  WriteRegStr HKCU "Software\RegisteredApplications" "JangmunZip" "Software\JangmunZip\Capabilities"

  ; 7) 연결 프로그램 목록용 Applications 등록
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}" "FriendlyAppName" "장문집"
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\shell\open\command" "" '"$INSTDIR\${EXE_NAME}" --open "%1"'
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".zip" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".7z" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".rar" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".tar" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".gz" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".tgz" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".xz" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".bz2" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".zst" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".iso" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".alz" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE_NAME}\SupportedTypes" ".egg" ""

  ; 탐색기에 연결 변경 알림 (SHCNE_ASSOCCHANGED)
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, i 0, i 0)'
SectionEnd

Section /o "바탕화면 바로가기" SecDesktop
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${EXE_NAME}"
SectionEnd

LangString DESC_SecCore ${LANG_KOREAN} "장문집 실행 파일과 라이선스 고지 (필수)"
LangString DESC_SecShell ${LANG_KOREAN} "우클릭 압축하기·알아서 풀기 메뉴와 압축 파일 연결 후보 등록 (기본 앱은 바꾸지 않음)"
LangString DESC_SecDesktop ${LANG_KOREAN} "바탕화면에 바로가기 추가"
LangString DESC_SecCore ${LANG_ENGLISH} "JangmunZip executable and license notices (required)"
LangString DESC_SecShell ${LANG_ENGLISH} "Explorer context menu and archive file association candidates (default app unchanged)"
LangString DESC_SecDesktop ${LANG_ENGLISH} "Add a desktop shortcut"
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} $(DESC_SecCore)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecShell} $(DESC_SecShell)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} $(DESC_SecDesktop)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; ---- 제거 (registry_plan::plan_unregister 대응) ------------------
Section "Uninstall"
  ; 장문집이 만든 키·값만 지운다. 다른 프로그램 키·UserChoice 미접촉.
  DeleteRegKey HKCU "${CLASSES}\*\shell\JangmunZip.Compress"
  DeleteRegKey HKCU "${CLASSES}\Directory\shell\JangmunZip.Compress"
  DeleteRegKey HKCU "${CLASSES}\Directory\Background\shell\JangmunZip.Open"
  DeleteRegKey HKCU "${CLASSES}\${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.zip\OpenWithProgids" "${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.7z\OpenWithProgids" "${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.rar\OpenWithProgids" "${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.tar\OpenWithProgids" "${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.gz\OpenWithProgids" "${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.tgz\OpenWithProgids" "${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.xz\OpenWithProgids" "${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.bz2\OpenWithProgids" "${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.zst\OpenWithProgids" "${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.iso\OpenWithProgids" "${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.alz\OpenWithProgids" "${PROG_ID}"
  DeleteRegValue HKCU "${CLASSES}\.egg\OpenWithProgids" "${PROG_ID}"
  DeleteRegKey HKCU "Software\JangmunZip"
  DeleteRegKey HKCU "${CLASSES}\Applications\${EXE_NAME}"
  DeleteRegValue HKCU "Software\RegisteredApplications" "JangmunZip"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, i 0, i 0)'

  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME} 제거.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"
  Delete "$DESKTOP\${APP_NAME}.lnk"

  Delete "$INSTDIR\${EXE_NAME}"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd

; ---- 코드 서명 (전제 조건 충족 시에만 활성화) --------------------
; 서명 인증서 확보 후 아래 주석을 해제한다. 서명 대상은 설치 파일과
; 내부 uninstall.exe 양쪽이다 (uninstall.exe는 !uninstfinalize).
; 전제·비용·SmartScreen 평판은 README.md "서명 전제" 참조.
; !finalize 'signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 "%1"'
; !uninstfinalize 'signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 "%1"'
