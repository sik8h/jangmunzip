# Win11 1단 우클릭 메뉴 (설계·시제품)

상태: **시제품**. 본체 빌드와 분리돼 있으며(루트 워크스페이스 비멤버),
실기(Windows 11 탐색기) 검증 전에는 배포하지 않는다.

## 결론

Windows 11 상단 메뉴 진입 경로는 하나뿐이다: `IExplorerCommand` COM DLL +
패키지 신원(희소 MSIX). 레지스트리 verb만으로는 "추가 옵션 표시" 아래
고전 메뉴에만 들어간다. 따라서 이 기능은 **설치형 배포 + 코드 서명**이
전제이며, 단일 EXE 포터블 배포에는 넣을 수 없다.

## 구성

| 파일 | 역할 |
|---|---|
| `src/lib.rs` | COM DLL 골격. 루트 "장문집" + 하위 "압축하기/알아서 풀기" |
| `sparse/AppxManifest.xml` | 희소 MSIX 신원·COM·메뉴 등록 선언 |
| `sparse/fusion-manifest.xml` | exe·DLL에 임베드할 신원 메타데이터 조각 |
| `scripts/build.ps1` | DLL 빌드 + makeappx 패키징 (+선택 서명) |
| `scripts/register.ps1` | 사용자 단위 등록/해제 (관리자 권한 없음) |

동작 방식:

1. 탐색기가 패키지 선언(`desktop4:FileExplorerContextMenus`)으로 루트
   명령을 상단 메뉴에 표시한다. 대상은 `*`(파일)와 `Directory`(폴더).
2. DLL은 대리 프로세스(dllhost)에서 STA로 실행되며, 선택 경로만 읽는다.
   `GetState`는 파일 I/O 없이 확장자만 판정한다(압축 파일 1개일 때만
   "알아서 풀기" 표시).
3. 클릭 시 DLL 옆의 `jangmunzip.exe`를 인자와 함께 실행한다.
   - 압축: `--compress <경로...>` (**본체 CLI 계약 추가 필요**, 아래 참조)
   - 알아서 풀기: `--smart-extract <경로>` (기존 헤드리스 플래그 재사용)
4. 인자 인용은 CommandLineToArgvW 규칙으로 직접 처리한다(셸 문자열 없음).

## 서명 (필수)

- 희소 MSIX는 **신뢰되는 인증서로 서명해야** 최종 사용자 PC에 등록된다.
  자체 서명 인증서는 개발 PC에서 Trusted People 저장소에 공개 인증서를
  넣은 경우에만 동작한다.
- `AppxManifest.xml`의 `Identity/Publisher`는 인증서 Subject와 정확히
  일치해야 하고, fusion manifest의 `publisher`도 같아야 한다.
- 즉 이 기능의 출시 게이트는 코드가 아니라 **코드 서명 인증서 확보**다.
  본체 EXE 서명과 같은 인증서를 쓰면 된다(별도 인증서 불필요).
- 대안인 느슨한(loose) 등록 `Add-AppxPackage -Register`는 개발자 모드/
  사이드로드 허용이 필요해 일반 배포 경로로 쓰지 않는다.

## 용량 영향

- 본체 `jangmunzip.exe`: 영향 없음(워크스페이스 비멤버, 코드 미포함).
  fusion manifest 임베드 시 수백 바이트 증가 수준.
- 추가 파일: `jangmunzip_shell.dll`(무의존성 Rust, opt-z+LTO+strip.
  실측은 MSVC 빌드 필요 — 추정 100~300KB) + 희소 MSIX(매니페스트만,
  수 KB) + 로고 PNG 3종.
- 단일 EXE 목표와 충돌하므로 **설치형(NSIS 등) 선택 구성**으로만 제공한다.
  포터블 사용자는 기존 고전 메뉴를 쓴다.

## 고전 메뉴와 공존

- 기존 HKCU verb(`jangmunzip-shell` 크레이트)는 Windows 10과 Win11
  "추가 옵션 표시"에서 그대로 동작한다. 둘을 동시에 등록하면 Win11에서
  상단 메뉴와 고전 메뉴 양쪽에 장문집이 보인다(중복).
- 권고: 설치 프로그램이 희소 패키지 등록에 **성공하면** 고전 verb 중
  압축/알아서 풀기만 등록하지 않고, 파일 연결(ProgID·OpenWithProgids)은
  유지한다. 등록 실패 시 고전 verb로 폴백한다.
- 해제 시 패키지 등록 해제와 고전 verb 해제를 함께 수행한다.

## 설치·업데이트·제거 규칙

- 등록: `Add-AppxPackage -Path <msix> -ExternalLocation <설치 폴더>`
  (사용자 단위, 관리자 권한 없음). 외부 위치는 exe와 DLL이 함께 있는
  폴더여야 하며, 등록 후 폴더를 옮기면 재등록 전까지 메뉴가 깨진다.
- 업데이트: `Identity/Version`을 올려야 한다. 같은 버전 재등록은 거부된다.
- 제거: `Get-AppxPackage Jangmunin.JangmunZip.Shell | Remove-AppxPackage`.
- 아키텍처: DLL이 x64라 패키지도 x64다. ARM64는 별도 패키지가 필요하다.

## 본체 쪽 선행 작업 (이 레인 범위 밖)

1. `jangmunzip.exe --compress <경로...>` 다중 선택 압축 화면 진입 추가.
   현재 고전 verb도 `--compress`/`--open`/`--extract-smart`를 호출하지만
   본체에는 `--smart-extract`만 있어, 고전 메뉴 포함 공통 계약 정리가 필요하다.
2. exe·DLL fusion manifest 임베드(빌드 스크립트).
3. 설치 프로그램에 등록/해제/폴백 로직 추가.

## 검증 상태

- 순수 정책(확장자 판정·인자 인용) 단위 테스트 2개 통과 (Linux).
- `cargo check --target x86_64-pc-windows-gnu` 통과 (COM 타입 검사).
- 미확인: MSVC DLL 링크·용량 실측, makeappx 패키징, 서명 등록,
  Win11 탐색기 실화면(상단 메뉴 표시·하위 메뉴·다중 선택·폴더 배경),
  dllhost 로딩 실패 시 동작, 로고 자산 부재 시 등록 허용 여부.

## 출처 (2026-12-20 확인)

- Microsoft, Integrate your desktop app with Windows using packaging
  extensions (desktop4:FileExplorerContextMenus + com:ComServer):
  https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/desktop-to-uwp-extensions
- Microsoft, Grant package identity by packaging with external location:
  https://learn.microsoft.com/en-gb/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps
- Microsoft, Windows app development best practices (Win11 메뉴 요건:
  IExplorerCommand + 패키지 신원):
  https://learn.microsoft.com/fi-fi/windows/apps/get-started/best-practices
