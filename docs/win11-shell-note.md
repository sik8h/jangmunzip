# Win11 우클릭 메뉴 단계적 도입안

상태: 설계 재검토 (2026-12-20). 원본 설계는
`packaging/win11-shell/README.md`(시제품)이며, 이 문서는 현재
HKCU verb 방식과의 단계적 도입 순서와 서명 요구를 정리한다.
배포·공개 결정은 별도 승인 사항이다.

## 현재 상태 (1단계, 이미 있음)

- HKCU verb + ProgID/OpenWithProgids (`crates/jangmunzip-shell`).
  관리자 권한 없음, 단일 EXE 포터블과 호환.
- Windows 10 우클릭 메뉴와 Win11 "추가 옵션 표시" 고전 메뉴에 표시.
- CLI 계약은 정렬 완료: `--compress`, `--open`, `--extract-smart`
  (커밋 322810a). Win11 시제품이 전제한 본체 선행 작업 중
  CLI 계약 항목은 해소됐다.
- 미확인: Windows 실기에서 메뉴 표시·실행 실화면.

## Win11 상단 메뉴의 전제 (2단계)

Win11 상단(1단) 메뉴 진입 경로는 하나뿐이다:
`IExplorerCommand` COM DLL + 패키지 신원(희소 MSIX).
레지스트리 verb만으로는 고전 메뉴에만 들어간다.

| 항목 | 요구 |
|---|---|
| 구성 | `jangmunzip_shell.dll`(추정 100~300KB, 실측 미확인) + 희소 MSIX(수 KB) + 로고 PNG 3종 |
| 배포 형태 | 설치형(NSIS 등) 선택 구성만 가능. 단일 EXE 포터블에는 넣을 수 없음 |
| 등록 | `Add-AppxPackage -ExternalLocation <설치 폴더>`, 사용자 단위, 관리자 권한 없음 |
| 업데이트 | `Identity/Version` 증가 필수, 같은 버전 재등록 거부 |
| 아키텍처 | x64 패키지. ARM64는 별도 패키지 필요 |
| 폴더 이동 | 등록 후 설치 폴더를 옮기면 재등록 전까지 메뉴 깨짐 |

## 서명 요구 (출시 게이트)

- 희소 MSIX는 **신뢰되는 인증서로 서명해야** 최종 사용자 PC에
  등록된다. 자체 서명은 개발 PC의 Trusted People 저장소에 공개
  인증서를 넣은 경우에만 동작하므로 일반 배포 불가.
- `AppxManifest.xml`의 `Identity/Publisher`와 fusion manifest의
  `publisher`가 인증서 Subject와 정확히 일치해야 한다
  (현재 `CN=REPLACE-WITH-CERTIFICATE-SUBJECT` 자리표시자).
- 본체 EXE 서명과 같은 인증서를 쓰면 되며 별도 인증서는 불필요.
  즉 이 기능의 출시 게이트는 코드가 아니라 **코드 서명 인증서
  확보**다. 인증서 종류·비용·SignPath 등 무료 서명 자격은 미확인.
- 느슨한(loose) 등록은 개발자 모드/사이드로드 허용이 필요해
  일반 배포 경로로 쓰지 않는다.

## 단계적 도입안

1. **1단계 (현재)**: HKCU verb 유지. 포터블·설치형 공통.
   Windows 실기 확인이 선행 과제.
2. **2단계 (서명 확보 후)**: 설치형에만 희소 MSIX 선택 구성 추가.
   - 설치 프로그램이 패키지 등록에 성공하면 고전 verb 중
     압축/알아서 풀기만 등록하지 않아 중복 표시를 피하고,
     파일 연결(ProgID·OpenWithProgids)은 유지.
   - 등록 실패 시 고전 verb로 폴백.
   - 제거 시 패키지 등록 해제와 고전 verb 해제를 함께 수행.
   - 포터블 사용자는 계속 고전 메뉴 사용(기능 차이 명시 필요).
3. **3단계 (선택)**: ARM64 패키지, 폴더 배경 메뉴 등 확장.
   수요 확인 후 결정.

## 남은 검증 (미확인)

- MSVC DLL 링크·용량 실측, makeappx 패키징, 서명 등록.
- Win11 탐색기 실화면: 상단 메뉴 표시·하위 메뉴·다중 선택·
  폴더 배경, dllhost 로딩 실패 시 동작, 로고 자산 요건.
- 코드 서명 인증서 확보 경로와 비용.

## 출처

- `packaging/win11-shell/README.md` 및 그 안의 Microsoft 문서
  링크 3건 (2026-12-20 확인).
