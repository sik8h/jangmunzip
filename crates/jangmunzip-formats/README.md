# jangmunzip-formats

장문집 나머지 포맷 해제 모듈. 해제 전용이며 생성(압축) API는 없다.

## 범위

| 포맷 | API | 비고 |
|---|---|---|
| RAR | `extract_rar` | rars, `write` 기능 끔, 암호·CJK 파일명 기능 켬 |
| TAR | `extract_tar` | 링크·장치 항목은 만들지 않고 건너뜀 |
| TAR+GZ/BZ2/XZ/ZST | `extract_tar_gz` 등 | |
| GZ/BZ2/XZ/ZST 단일 파일 | `extract_gz` 등 | |
| ISO 9660 | `extract_iso` | Joliet 우선, 읽기 전용, 파일로 흘려 씀 |

공통 방어선: `safe_join`(절대 경로·`..`·드라이브·콜론·심볼릭 링크 경유 거부),
`check_declared`와 쓰기 중 누적 검사(전체/항목 크기 상한, 압축 비율 상한, 항목 수 상한).
기본 상한은 전체·항목 각 8GiB, 비율 1000배(1MiB 이하 해제 제외), 항목 100,000개.
폭탄으로 중단하면 만들던 파일을 지운다.

## 의존성·라이선스 (직접 의존성, 2026-12-19 실측)

| 크레이트 | 버전 | 라이선스 | 용도 |
|---|---|---|---|
| rars | 0.13.4 | Apache-2.0 | RAR 해제 |
| tar | 0.4.47 | MIT OR Apache-2.0 | TAR |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | GZ (기본 rust_backend) |
| bzip2 | 0.6.1 | MIT OR Apache-2.0 | BZ2 |
| lzma-rust2 | 0.26.1 | Apache-2.0 | XZ (순수 Rust) |
| ruzstd | 0.9.1 | MIT | ZST 해제 |
| iso9660-joliet | 0.1.0 | MIT OR Apache-2.0 | ISO 읽기 (의존성 0) |

전이 의존성 중 표기가 다른 것: `libbz2-rs-sys` bzip2-1.0.6(BSD 계열 문구),
`encoding_rs` (Apache-2.0 OR MIT) AND BSD-3-Clause, `unicode-ident`
(MIT OR Apache-2.0) AND Unicode-3.0, `miniz_oxide` MIT OR Zlib OR Apache-2.0.
나머지는 MIT/Apache-2.0 계열이다. 개발 전용(dev) 의존성은 sha2(MIT OR Apache-2.0),
zstd(BSD-3-Clause, 샘플 생성용), rars write 기능(샘플 생성용)이며 배포물에 들어가지 않는다.

## 미확인

- RAR 분할 볼륨·암호 파일 실측(단일 파일·무암호만 테스트)
- ISO Joliet 한글 파일명·Rock Ridge 실측(기본 계층만 테스트, Rock Ridge 미지원)
- Windows 빌드 실측
- 큰 ISO(4GiB 초과 다중 익스텐트) 실측
