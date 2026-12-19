# 장문집 (JangmunZip)

광고 없이, 가볍게. 한국에서 받는 압축 파일은 다 여는 윈도우 압축 프로그램.

[English](README.en.md)

> 개발 중입니다. 아직 배포판은 없습니다.

## 원칙

- 광고 없음, 계정 없음, 추적 없음, 네트워크 호출 없음
- 회사·공공기관에서도 무료
- 무설치 단일 EXE, 목표 10MB 이하
- 소스 전체 공개

## 지원 포맷

| 포맷 | 압축 | 해제 | 비고 |
|---|---|---|---|
| ZIP | O | O | 빠름·보통·최대 |
| 7Z | O | O | LZMA2, 빠름·보통·최대 |
| ALZ | - | O | 해제 전용 |
| EGG | - | O | store/deflate/bzip2/LZMA/AZO, 분할·솔리드, ZipCrypto·AES·LEA 암호 |
| RAR | - | O | 해제 전용 |
| TAR·GZ·BZ2·XZ·ZST | - | O | |
| ISO | - | O | 읽기 전용 |

ALZ·EGG·RAR로 새로 압축하는 기능은 만들지 않습니다.

## 기능

- 한글 파일명 깨짐 자동 복구 (CP949 / UTF-8 / macOS 자소 분리)
- 분할 압축: ZIP·7Z 모두 100MB / 1GB 단계, `.001`부터 볼륨 자동 재조립
- 암호 압축: 7Z AES-256 (비밀번호 확인 입력, ZIP 암호 압축은 미지원)
- 드래그앤드롭, 우클릭 "압축하기 / 알아서 풀기", 미리보기·선택 해제
- 경로 탈출 차단, 압축 폭탄 경고
- 덮어쓰기 확인: 기존 파일이 있으면 취소(기본값)·건너뛰기·덮어쓰기 중 선택
- 라이트/다크 화면

## 현재 상태 (2026-12-19 실측)

- 테스트 113개 통과 (ZIP·7Z 왕복 해시, ALZ·EGG 전 방식·전 암호, 나머지 포맷, 셸 규칙)
- 실행 파일 용량 10.25MB (Linux 실측, 축소 패치 적용). Windows EXE 용량은 CI 실측 예정
- Windows EXE 용량·한글 입력·실화면은 CI/실기 확인 전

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
