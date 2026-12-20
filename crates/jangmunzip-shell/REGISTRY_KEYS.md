# 장문집 레지스트리 키·값 목록

기준: `jangmunzip-docs/WINDOWS_SHELL.md`. 모든 키는
`HKEY_CURRENT_USER\Software\Classes` 아래에만 만든다 (관리자 권한 없음).
`<exe>`는 장문집 실행 파일 절대 경로다. 등록 연산 60건, 해제 연산 19건이며
`src/registry_plan.rs`의 단위 테스트로 고정돼 있다.

## 등록 시 쓰는 키·값

### 파일·폴더 우클릭 "장문집으로 압축하기"

```
HKCU\Software\Classes\*\shell\JangmunZip.Compress
  (기본값)         = "장문집으로 압축하기"
  Icon             = "<exe>,0"
  MultiSelectModel = "Player"
HKCU\Software\Classes\*\shell\JangmunZip.Compress\command
  (기본값)         = "\"<exe>\" --compress \"%1\""

HKCU\Software\Classes\Directory\shell\JangmunZip.Compress          (위와 동일)
HKCU\Software\Classes\Directory\shell\JangmunZip.Compress\command  (위와 동일)
```

### 폴더 빈 곳 우클릭 "장문집 열기"

```
HKCU\Software\Classes\Directory\Background\shell\JangmunZip.Open
  (기본값) = "장문집 열기"
  Icon     = "<exe>,0"
HKCU\Software\Classes\Directory\Background\shell\JangmunZip.Open\command
  (기본값) = "\"<exe>\" --open \"%V\""     (%V = 현재 폴더)
```

### 압축 파일 ProgID

```
HKCU\Software\Classes\JangmunZip.Archive
  (기본값) = "압축 파일 (장문집)"
HKCU\Software\Classes\JangmunZip.Archive\DefaultIcon
  (기본값) = "<exe>,1"
HKCU\Software\Classes\JangmunZip.Archive\shell\open
  (기본값) = "장문집 열기"
HKCU\Software\Classes\JangmunZip.Archive\shell\open\command
  (기본값) = "\"<exe>\" --open \"%1\""
HKCU\Software\Classes\JangmunZip.Archive\shell\extract-smart
  (기본값) = "알아서 풀기"
  Icon     = "<exe>,0"
HKCU\Software\Classes\JangmunZip.Archive\shell\extract-smart\command
  (기본값) = "\"<exe>\" --smart-extract \"%1\""
```

### 파일 연결 후보 (OpenWithProgids, 확장자 12종)

```
HKCU\Software\Classes\.zip\OpenWithProgids   JangmunZip.Archive = ""
... .7z .rar .tar .gz .tgz .xz .bz2 .zst .iso .alz .egg 동일
```

기본 앱(UserChoice)은 해시로 보호돼 있어 쓰지 않는다. "연결 프로그램"
후보로만 등록하고, 기본 앱 지정은 Windows 설정 안내까지만 한다.

### Windows 설정 > 기본 앱 목록 (Capabilities)

```
HKCU\Software\JangmunZip\Capabilities
  ApplicationName = "장문집"
  ApplicationDescription = "광고 없이 가벼운 압축 프로그램"
  ApplicationIcon = "<exe>,0"
HKCU\Software\JangmunZip\Capabilities\FileAssociations
  .zip = "JangmunZip.Archive"   (확장자 12종 동일)
HKCU\Software\RegisteredApplications
  JangmunZip = "Software\JangmunZip\Capabilities"
HKCU\Software\Classes\Applications\jangmunzip.exe
  FriendlyAppName = "장문집"
HKCU\Software\Classes\Applications\jangmunzip.exe\shell\open\command
  (기본값) = "\"<exe>\" --open \"%1\""
HKCU\Software\Classes\Applications\jangmunzip.exe\SupportedTypes
  .zip = ""   (확장자 12종 동일)
```

이 등록으로 Windows 설정 > 앱 > 기본 앱 목록과 "연결 프로그램" 선택
화면에 장문집이 나타난다. 기본 앱 강제 지정은 Windows 정책상 불가하며,
사용자가 설정에서 확장자별로 직접 골라야 더블클릭 시 장문집으로 열린다.
단일 EXE는 정보 화면의 우클릭 메뉴 등록 버튼, 설치판은 설치 시 같은
등록을 수행한다.

## 해제 시 지우는 것 (장문집이 만든 것만)

키 전체 삭제 6건:

```
HKCU\Software\Classes\*\shell\JangmunZip.Compress
HKCU\Software\Classes\Directory\shell\JangmunZip.Compress
HKCU\Software\Classes\Directory\Background\shell\JangmunZip.Open
HKCU\Software\Classes\JangmunZip.Archive
HKCU\Software\JangmunZip
HKCU\Software\Classes\Applications\jangmunzip.exe
```

값 삭제 13건: 위 확장자 12종의 `OpenWithProgids`에서 `JangmunZip.Archive` 값과 `RegisteredApplications`의 `JangmunZip` 값만.
다른 프로그램 키·값과 UserChoice는 건드리지 않는다. 없는 키·값 삭제는 성공으로
취급한다(멱등).

## 적용 방식

- 등록/해제 후 `SHChangeNotify(SHCNE_ASSOCCHANGED)`로 Explorer에 알린다.
- exe를 옮기면 등록 경로가 깨지므로, 앱 시작 시 등록된 command의 exe 경로와
  현재 경로를 비교해 다르면 재등록을 제안한다 (`needs_reregister`).
- Windows 11에서는 고전 메뉴("추가 옵션 표시", Shift+F10) 아래에 표시된다.
  상단 모던 메뉴(COM DLL + 희소 패키지 + 서명)는 1차 범위 제외.
- 다중 선택 시 Explorer가 파일마다 프로세스를 띄울 수 있어, 앱 쪽 단일
  인스턴스 + 수집 시간 창 설계가 필요하다 (이 크레이트 범위 밖).
