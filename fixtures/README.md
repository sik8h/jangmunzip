# 테스트 픽스처

ALZ/EGG 해제 테스트에 쓰는 샘플 파일입니다. 바이너리 35개, 합계 약 24MB라
저장소에 직접 넣지 않습니다.

- 작은 파일(20KB 이하) 22개: `small/`에 base64 텍스트로 포함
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
