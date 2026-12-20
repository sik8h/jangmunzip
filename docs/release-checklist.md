# 장문집 릴리스 체크리스트

릴리스 한 번의 전체 순서다. 위에서 아래로, 건너뛰지 말고 체크하며 진행한다.
각 단계의 실측값(커밋 해시, CI 실행 번호, EXE 크기, SHA-256)은 그 자리에서 기록한다.

## 0. 시작 전 확인

- [ ] 이번 릴리스에 넣을 변경이 전부 로컬에 반영됐고 `cargo test -j2` 전체 통과를 확인했다.
- [ ] 보안 수정이 포함되면 `docs/security-review-*.md`에 내용이 기록돼 있다.
- [ ] 릴리스 게시 승인을 받았다. (게시·공개는 별도 승인 사항이다. "진행"만으로는 게시하지 않는다.)
- [ ] 외부 쓰기(업로드·게시·PR) 예상 승인 카드 횟수를 세어 한 번으로 묶는 경로를 정했다.

## 1. 버전 올리기

- [ ] 루트 `Cargo.toml`의 `version`을 새 버전으로 올린다. (예: `0.1.0` → `0.1.1`)
- [ ] 워크스페이스 멤버 크레이트가 버전을 상속하는지, 따로 적힌 곳이 없는지 검색한다.
  `grep -rn '^version' Cargo.toml crates/*/Cargo.toml`
- [ ] 앱 화면·정보 창·CLI `--version` 출력이 새 버전을 표시하는지 확인한다.
- [ ] README의 현재 버전·다운로드 링크 문구를 새 버전으로 갱신한다.

## 2. Cargo.lock 갱신 (오늘의 실수)

> **2026-12-20 실수 기록**: 버전을 올리고 `Cargo.lock` 갱신을 빠뜨린 채 반영했다.
> `Cargo.lock` 안의 워크스페이스 패키지 버전이 옛 값으로 남아, CI가 `--locked`로 빌드하면
> "lock 파일이 Cargo.toml과 맞지 않는다"는 오류로 실패하거나, 로컬과 CI의 의존성 해석이
> 어긋날 수 있다. 버전 변경과 `Cargo.lock` 갱신은 한 묶음이다. 절대 분리하지 않는다.

- [ ] 버전 변경 직후 `cargo update -w` 또는 `cargo build -j2`를 한 번 실행해 `Cargo.lock`을 갱신한다.
- [ ] `grep -A1 'name = "jangmunzip' Cargo.lock`으로 워크스페이스 패키지 버전이 새 버전인지 확인한다.
- [ ] `cargo build --locked -j2`가 통과하는지 확인한다. (CI와 같은 조건)
- [ ] 반영 파일 목록에 `Cargo.toml`과 `Cargo.lock`이 **둘 다** 들어 있는지 눈으로 확인한다.

## 3. 로컬 최종 검사

- [ ] `cargo test -j2` 전체 통과, 통과 개수를 기록한다.
- [ ] 릴리스 노트 초안을 작성한다. (`docs/release-notes-vX.Y.Z.md`)
  - 날짜, 다운로드 파일명, 테스트 개수를 실제 값으로 채운다.
  - EXE 용량과 SHA-256은 아직 자리표시자로 둔다. 5단계 실측 후 교체한다.
  - 자리표시자가 남은 상태에서는 게시하지 않는다.
- [ ] 알려진 한계(Windows 실기 미확인, 코드 서명 없음 등)가 노트에 명시돼 있다.

## 4. 반영과 CI 녹색 확인

- [ ] 변경 파일을 승인 카드 1회로 묶어 `main`에 반영한다.
  - `.github/workflows/ci.yml`은 연동 앱 권한 문제로 업로드가 막히므로, ci.yml 수정은 브라우저로 따로 한다.
  - 바이너리 파일(PNG 등)은 연동 앱 업로드가 안 되므로 브라우저로 올린다.
- [ ] GitHub Actions 최신 실행이 **성공(Success)** 인지 확인한다. 실행 번호와 커밋 해시를 기록한다.
  - Windows 작업과 Linux 작업이 둘 다 녹색이어야 한다.
  - 실패하면 원인을 고치고 다시 반영한다. **실패한 실행의 아티팩트나 이전 성공 실행의
    EXE로 게시하지 않는다.** (2026-12-20: CI #9 실패 시 #8 EXE 게시를 보류한 전례)
- [ ] CI가 만든 아티팩트 `jangmunzip-windows`가 이번 실행의 것인지 확인한다.

## 5. 아티팩트 해시 실측

- [ ] 성공한 실행의 아티팩트 `jangmunzip-windows`를 내려받는다.
- [ ] 압축을 풀어 `jangmunzip.exe`의 정확한 바이트 크기를 기록한다.
- [ ] SHA-256을 계산해 기록한다.
  - Linux/macOS: `sha256sum jangmunzip.exe`
  - PowerShell: `Get-FileHash .\jangmunzip.exe -Algorithm SHA256`
- [ ] 릴리스 노트의 용량·SHA-256 자리표시자를 실측값으로 교체한다.
- [ ] 아티팩트에 `LICENSE`, `THIRD_PARTY_NOTICES.md`가 함께 들어 있는지 확인한다.

## 6. 릴리스 게시

- [ ] GitHub Releases에서 새 릴리스를 만든다.
  - 태그: `vX.Y.Z` (예: `v0.1.1`)
  - 제목: `장문집 vX.Y.Z — 광고 없이 가볍게`
  - 본문: 릴리스 노트 최종본 (날짜·파일명·테스트 개수·용량·해시 교체 완료 상태)
- [ ] 자산으로 5단계에서 실측한 그 `jangmunzip.exe`를 업로드한다. 다른 빌드본을 올리지 않는다.
- [ ] 게시(Publish) 후 릴리스 페이지를 열어 확인한다.
  - [ ] 자산 파일명과 크기가 실측값과 같다.
  - [ ] 페이지에 표시되는 다이제스트와 본문의 SHA-256이 일치한다.
  - [ ] Latest로 표시된다.
- [ ] 릴리스 주소를 기록한다. (예: https://github.com/sik8h/jangmunzip/releases/tag/v0.1.1)

## 7. winget 갱신

- [ ] `packaging/winget/`의 매니페스트 3개를 새 버전으로 갱신한다.
  - `Jangmunin.JangmunZip.yaml` — PackageVersion
  - `Jangmunin.JangmunZip.installer.yaml` — InstallerUrl(새 릴리스 자산 주소), InstallerSha256(대문자 64자, 5단계 실측값)
  - `Jangmunin.JangmunZip.locale.ko-KR.yaml` — PackageVersion
  - 초안/자리표시자 주석이 남아 있으면 제거한다.
- [ ] 이전 버전 winget PR이 아직 열려 있으면, 그 PR이 머지된 뒤 갱신 PR을 올릴지
      같은 PR을 고칠지 먼저 정한다. (0.1.0 등록 PR #511638 전례)
- [ ] `microsoft/winget-pkgs` 포크에 `manifests/j/Jangmunin/JangmunZip/X.Y.Z/` 경로로
      매니페스트 3개를 추가해 PR을 제출한다.
  - 제목: `New package: Jangmunin.JangmunZip version X.Y.Z` (갱신이면 `Update` 형식 확인)
  - 본문에 릴리스 주소를 적는다.
- [ ] PR 주소와 자동 검사 결과를 기록한다. 검사 실패 시 매니페스트를 고쳐 같은 PR에 반영한다.

## 8. 마감 기록

- [ ] `STATE.md`에 릴리스 결과 한 줄을 추가한다. (버전, 날짜, EXE 크기, 해시, 릴리스 주소, winget PR 주소)
- [ ] README의 winget 표기를 실제 상태와 맞춘다. (등록 진행 중 / 등록 완료를 혼동하지 않는다)
- [ ] 미확인 항목(Windows 실기, SmartScreen 경고 등)이 남아 있으면 그대로 명시한다. 완료로 쓰지 않는다.

## 자주 하는 실수 모음

| 실수 | 결과 | 방지 |
|---|---|---|
| 버전만 올리고 `Cargo.lock` 미갱신 | CI `--locked` 빌드 실패, 의존성 불일치 | 2단계: 버전 변경과 lock 갱신을 한 묶음으로, 반영 목록에서 둘 다 확인 |
| CI 실패인데 이전 성공 EXE로 게시 | 수정 안 된 코드가 릴리스됨 | 4단계: 최신 실행 녹색 확인 전 게시 금지 |
| 릴리스 노트 자리표시자 잔존 | 잘못된 해시·용량 공개 | 3·5단계: 실측 후 교체, 게시 전 grep으로 자리표시자 0건 확인 |
| 자산으로 다른 빌드본 업로드 | 본문 해시와 자산 불일치 | 5·6단계: 실측한 그 파일을 올리고 페이지 다이제스트 대조 |
| winget 해시 소문자·옛 값 | winget 자동 검사 실패 | 7단계: 대문자 64자, 새 릴리스 실측값 사용 |
| ci.yml을 연동 앱으로 업로드 | 전체 업로드 403 거부 | 4단계: ci.yml은 브라우저로 수정 |
