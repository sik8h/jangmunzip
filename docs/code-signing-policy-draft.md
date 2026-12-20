# Code signing policy 절 초안 (SignPath 신청 준비용)

> 상태: 초안. README·릴리스 페이지에 아직 삽입하지 않았다.
> 근거: `docs/code-signing-note.md` (2026-12-20 조사, SignPath 공식 조건 https://signpath.org/terms.html).
> 주의: 아래 "Free code signing provided by SignPath.io..." 문구는 SignPath 승인·서명 적용이 확정된 뒤에만 게시한다. 승인 전에 게시하면 사실과 다른 표기가 된다. 신청 자체도 외부 신청이라 별도 승인이 필요하다.

## 삽입용 본문 (영문, README용)

아래 절을 README의 라이선스 절 뒤에 그대로 넣는 것을 전제로 작성했다.

---

## Code signing policy

Free code signing provided by SignPath.io, certificate by SignPath Foundation.

Only binaries built from this repository's own source code through the project's
automated CI (GitHub Actions) are submitted for signing. Each release signing
request is approved manually before the signed binary is published on the
GitHub Releases page. Third-party binaries are never signed under this policy.

### Team roles

- Authors (committers): [@sik8h](https://github.com/sik8h) — writes and commits code.
- Reviewers: [@sik8h](https://github.com/sik8h) — reviews pull requests before merge.
- Approvers: [@sik8h](https://github.com/sik8h) — approves each code signing request.

All team members use multi-factor authentication (MFA) on both GitHub and SignPath.

### Privacy policy

JangmunZip does not transfer any information to other networked systems unless
specifically requested by the user or the person installing or operating it.
The program contains no advertising, no user accounts, no tracking, and makes
no network calls of its own.

---

## 한국어 대조본 (검토용, 삽입 대상 아님)

## 코드 서명 정책

무료 코드 서명은 SignPath.io가 제공하고, 인증서는 SignPath Foundation 명의입니다.

이 저장소의 자체 소스 코드를 프로젝트 자동 빌드(CI, GitHub Actions)로 빌드한
바이너리만 서명 대상으로 제출합니다. 릴리스마다 서명 요청을 수동으로 승인한
뒤에만 서명본을 GitHub Releases에 게시합니다. 제3자 바이너리는 이 정책으로
서명하지 않습니다.

### 팀 역할

- Authors(커미터): @sik8h — 코드 작성·커밋
- Reviewers(검토자): @sik8h — 병합 전 풀 리퀘스트 검토
- Approvers(승인자): @sik8h — 서명 요청 승인

팀 전원이 GitHub와 SignPath 양쪽에서 다단계 인증(MFA)을 사용합니다.

### 개인정보 정책

장문집은 사용자 또는 설치·운영자가 명시적으로 요청하지 않는 한 어떤 정보도
다른 네트워크 시스템으로 전송하지 않습니다. 광고·계정·추적이 없고, 프로그램
자체가 네트워크 호출을 하지 않습니다.

## 게시 전 확인 목록

- [ ] SignPath 신청·승인 확정 후에만 "Free code signing provided..." 문구 게시
- [ ] GitHub 계정 MFA 실제 활성화 확인 (초안 문구는 활성화 전제 — 사실 확인 전 게시 금지)
- [ ] SignPath 계정 생성 시 MFA 활성화
- [ ] 역할 3종이 모두 @sik8h 1인인 점이 SignPath 심사에서 문제 없는지 신청 시 명시
- [ ] Slint 로열티프리 라이선스 사용 형태를 신청서에 그대로 밝혀 문의
      (모든 구성요소 OSI 라이선스 조건과의 충돌 여부 — `code-signing-note.md` 걸림돌 1)
- [ ] 서명 바이너리 메타데이터(제품명 JangmunZip·제품 버전) 강제 설정이
      빌드 산출물에 반영돼 있는지 확인
- [ ] 다운로드 페이지(릴리스 노트)에 기능 설명이 있는지 확인 (v0.1.0·v0.1.1 노트 충족)
- [ ] 제거 방법 안내: 무설치 단일 EXE라 파일 삭제로 제거됨을 README에 명시할지 결정
- [ ] 시스템 변경 고지: 우클릭 메뉴·파일 연결 등록은 사용자 실행 시에만
      HKCU에 등록됨을 정책 절 또는 README에 명시할지 결정

## 미확인

- 1인 팀의 역할 겸임 허용 여부 (공식 조건에 명시 없음, 심사 판단 사항)
- Slint 로열티프리 옵션이 SignPath 자격 조건 위반인지 여부
- 신규 프로젝트 평판 기준의 구체 수치 (공식 문서에 없음)
