# 장문집 정적 검사 보고서 (2026-12-20)

AWS 시드니 서버(muse-aws-main, t4g.small, ARM)에서 실행. 소스 수정 없이 검사만 했다.

## 실행 조건

- 소스: `~/workspace/jangmunzip-release`를 서버 `~/workspace/jangmunzip-clippy`로 동기화(target·.git 제외, 26MB)
- 도구: cargo 1.103.0-nightly, clippy 0.1.102, rustfmt 1.13.0-nightly (서버에 clippy·rustfmt 컴포넌트와 libfontconfig1-dev를 이번에 설치)
- 명령: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -j1` (nice 10, CARGO_BUILD_JOBS=1)
- 소요: fmt 0.6초, clippy 6분 23초 (의존성 최초 컴파일 포함). 1차 clippy는 fontconfig 부재로 중단됐고 설치 후 재실행해 완료

## 서버 실측

| 항목 | 시작(14:41 KST) | 종료(14:56 KST) |
|---|---|---|
| 부하(load avg 1/5/15분) | 3.63 / 2.93 / 1.52 | 2.40 / 2.89 / 2.40 |
| 메모리 사용 | 1.2GiB / 1.8GiB | 1.0GiB / 1.8GiB |
| 스왑 사용 | 1.0GiB / 2.0GiB | 81MiB / 2.0GiB |
| 디스크 여유 | 22GB | 21GB (사용률 28%) |

- 검사 중 다른 레인의 퍼징 작업이 같은 서버에서 병행 실행 중이라 부하가 높았다.
- 검사 폴더는 빌드 산출물 포함 706MB까지 늘었다. 정리 여부는 별도 결정.

## clippy 결과: 오류 0건, 경고 18건(고유)

크레이트별: formats lib 5, core lib 4, core 테스트 4, azo 테스트 4, app 1. 전부 경고이며 빌드는 성공했다(`Finished dev profile in 6m 23s`).

### 심각도순 목록

1. **중간 — 동일 블록 if** `crates/jangmunzip-app/src/main.rs:598` — `this if has identical blocks`. 분기 양쪽이 같아 조건이 무의미하거나 한쪽 구현 누락일 수 있어 확인 필요.
2. **낮음 — 죽은 코드** `crates/jangmunzip-core/src/motw.rs:103` — `zone_stream_body` 미사용 함수.
3. **낮음 — 중첩 if 축약 가능 5건** `crates/jangmunzip-formats/src/lib.rs:71, 248, 292, 371, 780` (collapsible_if).
4. **낮음 — &PathBuf → &Path 4건** core 테스트 `archive_ops.rs:14`, `security.rs:49`, `split_password.rs:38, 52` (ptr_arg).
5. **낮음 — &mut Vec → &mut [_] 2건** `crates/jangmunzip-azo/tests/roundtrip.rs:190, 196` (ptr_arg).
6. **낮음 — 인덱스 루프 2건** `crates/jangmunzip-azo/tests/roundtrip.rs:134, 141` (needless_range_loop).
7. **낮음 — 기타 관용구 3건** `motw.rs:74` chunks_exact 상수 크기, `core/src/lib.rs:497` map_or 단순화, `core/src/filename.rs:109` is_multiple_of 수동 구현.

보안 관련 경고(correctness·suspicious 계열)는 없었다.

## fmt 결과: 차이 157곳, 29개 파일

`cargo fmt --check` 종료 코드 1. 파일별 상위: alz-egg/src/lib.rs 25곳, core/src/archive_ops.rs 19곳, formats/tests/roundtrip.rs 16곳, app/src/main.rs 14곳, core/src/lib.rs 10곳.

- 생성 표 파일(cp949.rs 2곳)은 rustfmt 적용 시 표가 풀려 용량이 늘 수 있어 제외 설정(rustfmt.toml ignore 또는 #[rustfmt::skip]) 검토 필요.
- 나머지는 일괄 `cargo fmt` 한 번으로 정리 가능하나, 대규모 diff가 생기므로 반영 시점은 별도 결정.

## 미확인

- 로컬(비 nightly) 도구체인 기준 결과와 다를 수 있다. 서버는 nightly 1.103, 로컬은 1.100.1.
- clippy pedantic·nursery 등급은 실행하지 않았다(기본 등급만).
