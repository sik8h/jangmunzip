# 장문집 취약점 감사 보고서 (2026-12-20)

## 결론

- **알려진 취약점: 0건**
- **정보성 경고: 유지보수 중단(unmaintained) 7건**
- `cargo audit` 종료 코드: `0`
- 감사 대상 의존성: **569개**
- RustSec 권고 데이터베이스: **1,663건**

유지보수 중단 경고는 현재 알려진 취약점이 있다는 뜻은 아니다. 다만 앞으로 취약점이 발견돼도 수정이 늦거나 없을 수 있으므로, 상위 의존성 업데이트 때 함께 확인해야 한다.

## 실행 정보

| 항목 | 실측값 |
|---|---|
| 실행 위치 | AWS 시드니 서버 `muse-aws-main` (`ap-southeast-2`, t4g.small, Ubuntu 24.04 ARM) |
| 실행 시각 | 2026-12-20 14:40:16~14:40:34 KST |
| 도구 | `cargo-audit 0.23.0` |
| 설치 방식 | RustSec 공식 GitHub 릴리스의 `aarch64-unknown-linux-gnu` 사전 빌드 파일 설치 |
| 설치 파일 SHA-256 | `00eff3158429b9629abe8748e971f29f99ee53d4cff54a25072cbb15167bdda8` |
| 명령 | `cargo audit --file Cargo.lock --json` |
| 대상 | `~/workspace/jangmunzip-release/Cargo.lock` |
| Cargo.lock SHA-256 | `e93e9a42633b2331aeee836eabb8db41db6e1f5646f597d836cc2eedb71e025c` |
| RustSec DB 커밋 | `c5d0516f42507460e57f18636b3dccc07e4344cb` |
| RustSec DB 최종 갱신 | 2026-12-19T15:52:15+01:00 |
| 감사 JSON SHA-256 | `e299820e3941ce0044680f4b502761eeb13a44b9b44f3e07dd9500f2d17229ac` |

서버 메모리 2GiB와 다른 지속작업 레인의 빌드 부하를 고려해 소스 컴파일 설치 대신 공식 사전 빌드 파일을 사용했다. 서버에는 소스 전체가 아니라 `Cargo.lock`만 복사했다. 열쇠·비밀번호·개인정보는 올리지 않았다.

## 감사 결과 원문 요약

```text
database.advisory-count: 1663
lockfile.dependency-count: 569
vulnerabilities.found: false
vulnerabilities.count: 0
warnings.unmaintained: 7
exit status: 0
```

## 유지보수 중단 경고 7건

| 권고 | 패키지 | 버전 | 유입 경로 요약 | 판단 |
|---|---|---:|---|---|
| RUSTSEC-2025-0141 | `bincode` | 2.0.1 | `typed-index-collections` ← `i-slint-compiler` ← `slint-build` ← `jangmunzip-app` | 빌드 도구 경로. Slint 업데이트 때 교체 여부 확인 |
| RUSTSEC-2026-0543 | `chrono` | 0.4.46 | `i-slint-core` ← `i-slint-backend-winit`; `rars`도 직접 부모 | GUI·RAR 경로. 상위 패키지 업데이트 추적 |
| RUSTSEC-2026-0441 | `pin-utils` | 0.1.1 | `spin_on` ← `i-slint-renderer-skia` ← `i-slint-backend-winit` | Slint 그래픽 경로 |
| RUSTSEC-2026-0192 | `ttf-parser` | 0.25.1 | `owned_ttf_parser` ← `ab_glyph` ← `sctk-adwaita` ← `winit` ← `i-slint-backend-winit` | Linux GUI 글꼴 경로 |
| RUSTSEC-2026-0371 | `zbus_names` | 4.3.5 | `zbus` ← `i-slint-backend-winit` | Linux D-Bus 경로 |
| RUSTSEC-2026-0370 | `zvariant` | 5.15.1 | `zbus` ← `i-slint-backend-winit` | Linux D-Bus 경로 |
| RUSTSEC-2026-0372 | `zvariant_derive` | 5.15.1 | `zvariant` ← `zbus` ← `i-slint-backend-winit` | Linux D-Bus 경로 |

대부분 Slint·winit의 Linux GUI 의존성이다. 이번 감사는 대상 운영체제를 제한하지 않고 `Cargo.lock` 전체 569개를 검사했으므로, Windows 배포 파일에 실제로 포함되지 않는 플랫폼 전용 의존성도 포함된다.

## 서버 부하·자원 실측

감사 전후 서버에는 다른 지속작업 레인의 Rust 빌드도 함께 실행 중이었다. 따라서 아래 부하와 메모리 수치는 감사만의 사용량이 아니라 서버 전체 상태다.

| 시점 | 부하 평균(1/5/15분) | 메모리 사용/전체 | 사용 가능 메모리 | 스왑 사용/전체 | 디스크 사용/전체, 여유 |
|---|---|---|---|---|---|
| 감사 전 14:40:16 KST | 3.35 / 2.68 / 1.34 | 1.6GiB / 1.8GiB | 209MiB | 1.7GiB / 2.0GiB | 6.3G / 29G, 22G |
| 감사 후 14:40:34 KST | 3.97 / 2.84 / 1.41 | 1.4GiB / 1.8GiB | 408MiB | 1.8GiB / 2.0GiB | 6.4G / 29G, 22G |
| 확인 14:40:51 KST | 3.83 / 2.89 / 1.46 | 1.3GiB / 1.8GiB | 487MiB | 1.6GiB / 2.0GiB | 6.4G / 29G, 22G |

감사 프로세스 자체의 실측값은 다음과 같다.

| 항목 | 실측값 |
|---|---:|
| 경과 시간 | 17.33초 |
| 사용자 CPU 시간 | 3.78초 |
| 시스템 CPU 시간 | 0.75초 |
| 최대 RSS | 97,968KiB (약 95.7MiB) |
| 종료 코드 | 0 |

서버에 남은 감사 관련 용량은 작업 폴더 18MB, `cargo-audit` 실행 파일 13MB, RustSec 권고 데이터베이스 65MB였다.

## 후속 권고

1. 릴리스 전마다 같은 `Cargo.lock` 기준으로 `cargo audit`를 다시 실행한다.
2. Slint·winit·rars 업데이트 시 위 7건의 해소 여부를 확인한다.
3. 유지보수 중단 경고까지 실패로 처리하려면 CI에서 `cargo audit --deny warnings` 사용을 별도로 결정한다. 현재 경고 7건 때문에 그 설정에서는 실패한다.
4. Windows 배포 파일 기준 감사가 필요하면 대상 플랫폼을 제한한 별도 실행 결과를 함께 남긴다.
