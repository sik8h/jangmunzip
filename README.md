# 장문집 (JangmunZip)

광고 없이, 가볍게. 한국에서 받는 압축 파일은 다 여는 윈도우 압축 프로그램.

[English](README.en.md)

> **v0.1.2 게시됨 (2026-12-20).** 다운로드: [GitHub Releases](https://github.com/sik8h/jangmunzip/releases/tag/v0.1.2) — `jangmunzip.exe` 약 8.2MiB, 무설치 단일 파일. winget 등록 진행 중.

[<img src="docs/made-with-slint.png" alt="Made with Slint" width="160">](https://slint.dev)

![장문집 메인 화면](docs/screenshots/main.png)

## 원칙

- 광고 없음, 계정 없음, 추적 없음, 네트워크 호출 없음
- 회사·공공기관에서도 무료
- 무설치 단일 EXE (v0.1.3 약 8.2MiB)
- 소스 전체 공개

## 지원 포맷

| 포맷 | 압축 | 해제 | 비고 |
|---|---|---|---|
| ZIP | O | O | 빠름·보통·최대, AES-128/192/256 암호 해제 |
| 7Z | O | O | LZMA2, 빠름·보통·최대, 헤더 암호화(파일명 은닉) 해제 |
| ALZ | - | O | 해제 전용 |
| EGG | - | O | store/deflate/bzip2/LZMA/AZO, 분할·솔리드, ZipCrypto·AES·LEA 암호 |
| RAR | - | O | 해제 전용 |
| TAR·GZ·BZ2·XZ·ZST | - | O | |
| ISO | - | O | 읽기 전용 |

ALZ·EGG·RAR로 새로 압축하는 기능은 만들지 않습니다.

## 기능

![압축 설정](docs/screenshots/compress.png)
![내용 미리보기](docs/screenshots/preview.png)

- 한글 파일명 깨짐 자동 복구 (CP949 / UTF-8 / macOS 자소 분리)
- 분할 압축: ZIP·7Z 모두 100MB / 1GB 단계, `.001`부터 볼륨 자동 재조립
- 암호 압축: 7Z AES-256 (비밀번호 확인 입력, ZIP 암호 압축과 7Z 헤더 암호화 압축은 미지원)
- 암호 해제: ZIP AES-128/192/256, 7Z 헤더 암호화(파일명 은닉) 지원 — 비밀번호 입력 후 목록·선택 풀기·알아서 풀기 가능
- 드래그앤드롭, 우클릭 "압축하기 / 알아서 풀기", 미리보기·선택 풀기
- 무결성 검사: 목록 화면 "무결성 검사" 버튼 또는 명령줄 `--test <파일>` — 전 항목을 임시 폴더에 실제 디코딩해 검증하고 삭제하므로 사용자 폴더에 남지 않음 (암호 파일은 비밀번호 입력 후 검사)
- 경로 탈출 차단, 압축 폭탄 경고
- 덮어쓰기 확인: 기존 파일이 있으면 취소(기본값)·건너뛰기·덮어쓰기 중 선택
- 라이트/다크 화면

## 현재 상태 (2026-12-20 실측)

- v0.1.3 릴리스 게시: [다운로드](https://github.com/sik8h/jangmunzip/releases/tag/v0.1.3) (`jangmunzip.exe` 약 8.2MiB)
- 테스트 174개 통과 (ZIP·7Z 왕복 해시, ALZ·EGG 전 방식·전 암호, 나머지 포맷, 셸 규칙)
- winget 등록 PR 제출됨, 심사 대기 중
- 한글 입력·실화면은 Windows 실기 확인 전

## 업데이트

장문집 자체는 네트워크 호출을 하지 않으며 자동 업데이트도 없습니다. 새 버전은 [GitHub Releases](https://github.com/sik8h/jangmunzip/releases)에서 받아 기존 `jangmunzip.exe`를 교체해 주세요.

winget 등록 PR이 병합된 뒤에는 아래 명령으로 업데이트할 수 있습니다. **아직 병합 전이라 지금은 사용할 수 없습니다.**

```powershell
winget upgrade --id Jangmunin.JangmunZip
```

## 빌드

```sh
# ALZ/EGG 테스트 픽스처 받기 (최초 1회, 약 24MB, 해시 검증 포함)
bash fixtures/fetch-fixtures.sh        # Windows: fixtures/fetch-fixtures.ps1

cargo test --locked
cargo build --release --locked
```

픽스처는 EggDotNet(MIT)의 테스트 파일을 고정 커밋에서 받아 SHA-256으로 검증합니다.
작은 픽스처는 `fixtures/small/`에 base64 텍스트로 포함돼 있습니다.

## 라이선스

장문집 소스 코드는 MIT 라이선스입니다. 포함된 제3자 구성요소는 각 라이선스를 따르며, 목록과 고지는 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)를 보세요.

이 앱은 Slint를 사용합니다. [Made with Slint](https://slint.dev)
