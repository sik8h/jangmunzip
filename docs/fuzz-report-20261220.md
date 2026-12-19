# 퍼징 보고서 2026-12-20

장시간 퍼징과 7Z/RAR 실파일 시드 확장 결과입니다.

## 실행 환경

- 일시: 2026-12-20 03:33~03:57 KST
- 도구: cargo-fuzz 0.13.2, cargo 1.103.0-nightly (7eba9fe95), libFuzzer + AddressSanitizer
- 빌드 병렬도: `CARGO_BUILD_JOBS=2`, 타깃 순차 실행
- 공통 옵션: `-max_total_time=300 -max_len=1048576 -rss_limit_mb=2048 -timeout=10`
- 생성 코퍼스는 저장소 코퍼스를 오염시키지 않도록
  `fuzz/target/fuzz-work-20261220/corpus-<target>/` 복사본에서 실행했습니다.
  원본 로그는 같은 폴더의 `logs/`에 있습니다(빌드 산출물이라 커밋 대상 아님).

## 결과

| 타깃 | 표면 | 실행 시간 | 실행 횟수 | 평균 exec/s | 최종 cov/ft | 코퍼스 | 최대 RSS | 크래시 |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: | ---: |
| `alz_egg_parse` | ALZ+EGG 파싱·제한 해제 | 301초 | 343,455 | 1,141 | 3,717 / 18,298 | 928개 | 671MB | 0건 |
| `zip_list` | ZIP 목록·중복 검사·파일명 복구 | 301초 | 861,302 | 2,861 | 1,670 / 5,952 | 972개 | 483MB | 0건 |
| `sevenz_list` | 7Z 목록 | 301초 | 1,411,840 | 4,690 | 4,090 / 10,773 | 788개 | 459MB | 0건 |

- 합계 903초, 2,616,597회 실행, 크래시·타임아웃·OOM 0건.
  `fuzz/artifacts/`에 남은 입력이 없습니다. 종료 코드 3종 모두 0.
- `alz_egg_parse`는 입력마다 `parse_egg`와 `parse_alz`를 모두 호출하므로
  ALZ·EGG 두 파서를 함께 덮습니다. 다만 시드는 EGG 4종뿐이고
  ALZ 전용 실파일 시드는 없습니다(유일한 ALZ 픽스처 `defaults.alz`가
  2.48MB로 코퍼스 시드로는 과대). ALZ 헤더 이후 경로 커버리지는
  변이로 도달한 범위까지만 확인된 것입니다.
- `sevenz_list`는 이번에 추가한 실파일 시드 3종으로 실행했습니다.
  기존 시드는 8바이트 헤더뿐이었습니다.

## 추가한 시드

전부 외부 파일이 아니라 이 저장소에서 직접 생성한 실파일입니다.
내용물은 자체 작성 한국어 텍스트와 결정적 패턴 바이너리뿐입니다.
출처·라이선스 상세는 `fixtures/README.md`의
"7Z/RAR 퍼징 시드" 절에 기록했습니다.

| 파일 | 크기 | 생성 도구 | 비고 |
| --- | ---: | --- | --- |
| `fixtures/small/korean_lzma2.7z.b64` | 800B | 장문집 코어(MIT)+sevenz-rust2 0.28(Apache-2.0) | LZMA2, 한글명·하위 폴더·빈 파일 |
| `fixtures/small/aes256.7z.b64` | 16,279B | 같음 | AES-256, 비밀번호 `jangmunzip-fuzz` |
| `fixtures/small/many_files.7z.b64` | 2,017B | 같음 | 작은 파일 50항목 |
| `fixtures/small/rar5_korean.rar.b64` | 331B | rars 0.13.4(Apache-2.0) 쓰기 API | RAR5, 한글명·하위 폴더·빈 파일 |
| `fixtures/small/rar4_legacy.rar.b64` | 384B | 같음 | RAR4 구형 포맷 |
| `fixtures/small/rar5_solid_password.rar.b64` | 417B | 같음 | RAR5 솔리드+암호, 비밀번호 `jangmunzip-fuzz` |

- 7Z 3종은 `fuzz/corpus/sevenz_list/`에도 `korean-lzma2`, `aes256`,
  `many-files`로 복사해 이번 퍼징에 사용했습니다.
- SHA-256 6건을 `fixtures/SHA256SUMS.txt`에 추가했습니다.
  base64 디코딩본 해시가 기록값과 일치함을 확인했습니다.
- 시드 6종 모두 제품 API(`list_archive` +
  `extract_archive_with_password`)로 목록·해제 왕복을 확인했습니다
  (항목 수 3/3/50/3/2/2, 추출 파일 수 동일).

## 미확인·후속

- RAR 전용 퍼징 타깃이 아직 없습니다. RAR 시드는 픽스처로만
  추가했고, `rar_list` 타깃 신설은 후속 작업입니다.
- ALZ 전용 소형 실파일 시드가 없습니다. 소형 ALZ를 만들 수단이
  없어(생성 기능 없음이 제품 방침) 외부 샘플 확보가 필요합니다.
- 실행 중 다른 레인이 `jangmunzip-formats` 수정과 테스트를
  병행하고 있어, 코드가 완전히 동결된 상태의 실행은 아닙니다.
  크래시 0건 판정 자체에는 영향이 없으나, 최종 릴리스 전
  동결 상태에서 재실행하는 편이 좋습니다.
- Windows 실기 퍼징은 하지 않았습니다(Linux x86_64만).
