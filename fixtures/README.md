# 테스트 픽스처

ALZ/EGG 해제 테스트에 쓰는 샘플 파일입니다. 바이너리 35개, 합계 약 24MB라
저장소에 직접 넣지 않습니다.

- 작은 파일(20KB 이하) 28개: `small/`에 base64 텍스트로 포함
  (ALZ/EGG 22개 + 아래 7Z/RAR 시드 6개)
- 큰 파일 13개: `fetch-fixtures.sh` / `fetch-fixtures.ps1`로 내려받아
  `SHA256SUMS.txt` 해시와 대조한 뒤 `crates/jangmunzip-alz-egg/tests/fixtures/`에 둡니다

## 출처와 라이선스

- 출처: EggDotNet 테스트 파일
  (https://github.com/akolman/EggDotNet, 고정 커밋
  `78b64f54026a8687dac1cdd4c86eb5fe5abf04ae`,
  경로 `src/EggDotNet.Tests/test_files/`)
- 라이선스: MIT, Copyright (c) 2026 Andrew Kolman.
  MIT는 복제·재배포를 허용하며 저작권·허가 고지 보존이 조건입니다.
  이 저장소는 큰 파일을 재배포하지 않고 원본에서 내려받는 방식을 택했고,
  작은 파일의 base64 사본에는 이 고지가 적용됩니다.
- 기대 크기·SHA-256 값은 EggDotNet.Tests/UnitTest1.cs(MIT)에서 가져왔습니다.

## 7Z/RAR 퍼징 시드 (2026-12-20 추가)

외부 파일을 가져오지 않고 이 저장소에서 직접 생성한 실파일 시드입니다.
내용물은 자체 작성한 한국어 텍스트와 결정적 패턴 바이너리뿐이라
제3자 저작물이 없습니다. 생성 도구와 라이선스는 다음과 같습니다.

- 7Z 3종: 장문집 코어(`jangmunzip-core`, MIT)의 압축 API로 생성.
  내부 코덱은 sevenz-rust2 0.28(Apache-2.0).
  - `korean_lzma2.7z` (800B): LZMA2, 한글 파일명·하위 폴더·빈 파일 3항목
  - `aes256.7z` (16,279B): AES-256 암호, 비밀번호 `jangmunzip-fuzz`
  - `many_files.7z` (2,017B): 작은 파일 50항목
  - 같은 3종을 `fuzz/corpus/sevenz_list/`에도 시드로 복사했습니다.
- RAR 3종: rars 0.13.4(Apache-2.0)의 쓰기 API로 생성(제품에는 해제만 노출).
  - `rar5_korean.rar` (331B): RAR5, 한글 파일명·하위 폴더·빈 파일 3항목
  - `rar4_legacy.rar` (384B): RAR4 구형 포맷 2항목
  - `rar5_solid_password.rar` (417B): RAR5 솔리드+암호,
    비밀번호 `jangmunzip-fuzz` (헤더는 평문)
- 라이선스: 시드 파일 자체는 이 저장소와 같은 MIT로 배포합니다.
- SHA-256은 `SHA256SUMS.txt` 끝 6줄에 기록했습니다. 생성 시각이
  아카이브에 들어가므로 재생성하면 해시는 달라집니다.
