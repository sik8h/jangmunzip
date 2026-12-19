# 장문집 NSIS 설치판 (초안)

포터블 단일 EXE가 주력이고, 설치판은 보조 배포 경로다. 이 폴더는
설치판 스크립트 초안이며, 릴리스 자산으로 올리기 전 Windows 실기
검증이 필요하다.

## 구성

| 파일 | 내용 |
|---|---|
| `jangmunzip.nsi` | 설치·제거 스크립트 (MUI2, 한국어/영어) |
| `build.ps1` | Windows 빌드 절차 (아이콘 생성 포함) |

## 설치 동작

- **사용자 단위 설치**: 관리자 권한 없음. 기본 위치
  `%LOCALAPPDATA%\Programs\JangmunZip`, 레지스트리는 HKCU에만 기록.
- **본체(필수)**: `jangmunzip.exe`, `LICENSE`,
  `THIRD_PARTY_NOTICES.md`, 제거 프로그램, 프로그램 추가/제거 항목,
  시작 메뉴 바로가기.
- **탐색기 연동(선택, 기본 켬)**:
  `crates/jangmunzip-shell/src/registry_plan.rs`의
  `plan_register`와 1:1 대응한다.
  - 파일·폴더 우클릭 "장문집으로 압축하기" (`--compress "%1"`)
  - 폴더 빈 곳 우클릭 "장문집 열기" (`--open "%V"`)
  - ProgID `JangmunZip.Archive` + 열기/알아서 풀기
    (`--open "%1"`, `--extract-smart "%1"`)
  - 확장자 12종(zip·7z·rar·tar·gz·tgz·xz·bz2·zst·iso·alz·egg)
    `OpenWithProgids` 후보 등록. **기본 앱은 강제하지 않는다**
    (UserChoice 미접촉).
- **바탕화면 바로가기(선택, 기본 끔)**.
- 무인 설치: `JangmunZip-<버전>-setup-x64.exe /S`
  (winget `InstallerType: nsis` 전환 시 `SilentInstall` 대응).
- 업그레이드: 같은 폴더에 덮어쓰며, 실행 중이면 안내 후 중단 가능.

## 제거 동작

`plan_unregister`와 1:1 대응한다. 장문집이 만든 verb 키·ProgID·
`OpenWithProgids` 값만 지우고, 다른 프로그램 키와 UserChoice는
건드리지 않는다. 설치 파일·바로가기·추가/제거 항목을 제거한다.
사용자 설정 파일이 생기면 제거 시 보존/삭제 선택을 추가할 것(미정).

## 빌드 절차

전제: NSIS 3.x, Windows release EXE, 아이콘(.ico는 저장소에 없고
`tools/make-icon.py`로 생성 — CI windows 잡과 동일).

```powershell
cargo build --release --locked
pwsh packaging/nsis/build.ps1 -Version 0.1.0
# 산출물: packaging/nsis/JangmunZip-0.1.0-setup-x64.exe + SHA-256 출력
```

직접 호출:

```powershell
makensis /DVERSION=0.1.0 packaging/nsis/jangmunzip.nsi
```

주입 가능 정의: `VERSION`, `APP_EXE`, `APP_ICON`, `LICENSE_FILE`,
`NOTICES_FILE` (기본값은 저장소 루트 기준 상대 경로).

## 로컬 빌드 실증 (2026-12-20)

- makensis v3.09(Linux)로 스크립트 컴파일 성공, 경고 0건.
- 페이로드는 Linux release 바이너리(10,248,832바이트)로 대체한
  컴파일 실증이다. 설치 파일 총 **4,532,869바이트(약 4.53MB)**,
  압축률 42.8% (LZMA solid).
- Windows EXE 페이로드·설치 실행·제거·우클릭 실동작은 **미확인**
  (Windows 실기 또는 CI 단계 추가 필요).

## 용량 영향

- 설치 파일은 EXE를 LZMA로 압축하므로 포터블 EXE(약 10.25MB)보다
  작다. 위 실증 기준 약 4.53MB.
- 설치 후 디스크 사용량은 EXE+고지 문서+제거 프로그램
  (약 110KB) 수준이다. `EstimatedSize`는 자리표시자(10240KB)이며
  릴리스 실측 후 갱신한다.

## 서명 전제

- 현재 1차 배포는 **미서명 + SHA-256 공개**가 확정 방침이다.
  미서명 설치 파일은 SmartScreen 경고가 뜬다.
- 서명하려면 OV/EV 코드 서명 인증서가 필요하고, 스크립트 끝의
  `!finalize`/`!uninstfinalize` 주석을 해제해 설치 파일과 내부
  `uninstall.exe` 양쪽에 서명한다(타임스탬프 필수).
- EV 인증서의 SmartScreen 즉시 평판 혜택은 2024년에 제거됐고,
  Azure Trusted Signing은 한국 개인 자격이 없어 1차 범위 밖이다.
  인증서 구매·신청은 별도 승인 사항이다.

## 알려진 간극 (선행 과제)

- registry_plan의 verb 플래그 `--extract-smart`·`--open`과 앱 CLI
  (`--smart-extract`, `--open`은 GUI 경로로 흡수)의 명칭이 어긋난다.
  설치판은 registry_plan(SSOT)을 그대로 따랐으므로, 앱 쪽 플래그
  정합이 먼저 확정돼야 우클릭 실동작이 보장된다.
- Win11 1단 우클릭 메뉴는 `packaging/win11-shell`의 희소 패키지가
  담당하며, 설치판 연동 여부(등록 스크립트 호출)는 미정이다.
- winget 매니페스트는 현재 portable 초안이다. 설치판으로 전환하면
  `InstallerType: nsis`와 무인 설치 스위치로 교체해야 한다.
