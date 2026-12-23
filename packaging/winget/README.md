# winget 매니페스트 (제출됨, 심사 대기 중)

`Jangmunin.JangmunZip` 패키지의 winget 매니페스트 3종이다.
**2026-12-19에 `microsoft/winget-pkgs`에 등록 PR을 제출했고, 아직 병합 전
(심사 대기 중)이라 `winget install`로는 설치되지 않는다.**
버전별 매니페스트는 `0.1.1/`, `0.1.2/` 폴더에 있다. 이 폴더 바로 아래
3개 파일은 0.1.0 초안이다. 아래 절차는 다음 버전을 제출할 때도 쓴다.

## 파일

| 파일 | ManifestType | 내용 |
|---|---|---|
| `Jangmunin.JangmunZip.yaml` | version | 버전·기본 로케일(ko-KR) |
| `Jangmunin.JangmunZip.installer.yaml` | installer | portable EXE, x64, 사용자 범위 |
| `Jangmunin.JangmunZip.locale.ko-KR.yaml` | defaultLocale | 한국어 설명·라이선스·태그 |

- 스키마: ManifestVersion 1.12.0 (2026-12-20 기준 Microsoft Learn 최소 스키마 표기)
- 설치 방식: 무설치 단일 EXE라 `InstallerType: portable`. winget이 EXE를
  관리 폴더에 복사하고 `jangmunzip` 명령 별칭과 앱 목록 등록을 만든다.
- 제출 시 저장 위치: `microsoft/winget-pkgs` 저장소의
  `manifests/j/Jangmunin/JangmunZip/<버전>/` 아래에 위 3개 파일을 둔다.

## 제출 전 필요 조건

1. **릴리스 자산 확정**: Windows EXE를 GitHub Releases에 버전 고정 URL로 공개한다.
   `latest` 같은 이동 URL은 정책상 불가하다.
2. **자리표시자 교체**: `installer.yaml`의 `InstallerUrl`을 실제 자산 URL로,
   `InstallerSha256`을 자산의 실제 SHA-256(대문자 64자)으로 바꾼다.
   세 파일의 `PackageVersion`도 실제 릴리스 버전과 일치시킨다.
3. **로컬 검증** (Windows에서):
   ```powershell
   winget validate --manifest packaging\winget
   winget install --manifest packaging\winget
   ```
   설치 후 `jangmunzip` 명령 실행, 업그레이드·제거 동작을 확인한다.
4. **식별자 중복 확인**: 제출 직전 `winget search Jangmunin.JangmunZip`과
   winget-pkgs 저장소에서 같은 식별자가 없는지 다시 확인한다.
   (2026-12-19 조회에서는 점유 없음. 제출 시점 재확인 필요)
5. **정책 확인**: winget-pkgs 기여 정책상 설치 파일은 제출자가 배포 권한을
   가진 것이어야 하고, 자동 검증(설치 테스트·해시 대조·악성코드 검사)을
   통과해야 한다. 미서명 EXE는 SmartScreen 경고가 뜰 수 있으며,
   코드 서명 여부는 별도 결정 사항이다.

## 제출 절차 (승인 후에만)

제출은 외부 공개 행위이므로 사용자 별도 승인 후 진행한다.

방법 A — wingetcreate (권장):
```powershell
winget install wingetcreate
wingetcreate submit --token <GitHub 토큰> packaging\winget
```
`microsoft/winget-pkgs`에 PR이 생성된다. 토큰은 코드·문서에 기록하지 않는다.

방법 B — 수동 PR:
1. `microsoft/winget-pkgs`를 포크한다.
2. `manifests/j/Jangmunin/JangmunZip/<버전>/`에 매니페스트 3종을 복사한다.
3. PR을 열고 자동 검증 결과와 리뷰어 지적을 반영한다.

## 미확인·결정 필요

- Windows EXE 실측 용량·실행 확인 (CI/실기 게이트 통과 전)
- 릴리스 자산 파일명 규칙 확정 (현재 초안: `jangmunzip-<버전>-x64.exe`)
- en-US 로케일 파일 추가 여부 (해외 사용자용, 선택 사항)
- 코드 서명 여부와 SmartScreen 대응
- `FileExtensions` 등록이 portable 설치에서 파일 연결까지 만드는지는
  실기 확인 필요 (현재 앱 자체 우클릭·연결 등록 코드와 중복 가능)
