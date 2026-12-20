# 장문집 통합 최종 검사 (2026-12-20)

- 실행 시각: 2026-12-20 15:26~15:31 KST
- 대상: `~/workspace/jangmunzip-release` (워크스페이스 버전 0.1.1)
- 도구: cargo 1.100.1
- 임시 폴더: `/tmp` 용량 부족(검사 시작 시 512M 중 167M 여유)을 피하려고 `TMPDIR=~/workspace/.tmp-jzm-final`로 우회

## 검사로 확인한 것

### 전체 테스트

명령: `TMPDIR=~/workspace/.tmp-jzm-final ~/.cargo/bin/cargo test -j2`

결과 원문 요약:

```text
test result: ok. 19 passed; 0 failed (alz-egg fixtures)
test result: ok. 5 passed; 0 failed (app)
test result: ok. 10 passed; 0 failed (azo)
test result: ok. 3 passed; 0 failed (azo fixtures)
test result: ok. 4 passed; 0 failed (azo roundtrip)
test result: ok. 13 passed; 0 failed (core)
test result: ok. 7 passed; 0 failed (core archive_ops)
test result: ok. 1 passed; 0 failed (core motw)
test result: ok. 4 passed; 0 failed (core overwrite)
test result: ok. 2 passed; 0 failed (core password)
test result: ok. 4 passed; 0 failed (core roundtrip)
test result: ok. 3 passed; 0 failed (core roundtrip_property)
test result: ok. 23 passed; 0 failed (core security)
test result: ok. 13 passed; 0 failed (core split_password)
test result: ok. 24 passed; 0 failed (formats roundtrip)
test result: ok. 5 passed; 0 failed (lea)
test result: ok. 21 passed; 0 failed (shell)
합계: 161 passed; 0 failed; 0 ignored (빈 스위트·doc-test 포함 26개 스위트 전부 ok, 종료 코드 0)
```

### 릴리스 빌드 용량

명령: `TMPDIR=~/workspace/.tmp-jzm-final ~/.cargo/bin/cargo build --release -j2`

결과 원문:

```text
   Compiling jangmunzip-app v0.1.1
    Finished `release` profile [optimized] target(s) in 2m 20s
target/release/jangmunzip 10553536 bytes
92aed997061ba57b37dabe9d2f16776f6f31e19f974d2acc1d1365e675e0036e  target/release/jangmunzip
```

- Linux 릴리스 바이너리: **10,553,536바이트 = 10.06MiB (10.55MB)**
- 형식: ELF 64-bit x86-64, stripped
- SHA-256: `92aed997061ba57b37dabe9d2f16776f6f31e19f974d2acc1d1365e675e0036e`
- 참고: 이전 실측 Linux 10,252,032바이트보다 301,504바이트 증가. Windows EXE 실측(7.83MiB, v0.1.1 릴리스 자산)과는 다른 플랫폼·빌드라 직접 비교 대상이 아님.

## 화면에서 직접 본 것

- 없음. 이번 검사는 테스트와 빌드 실측만 수행했고 GUI 화면은 열지 않았다.

## 확인하지 못한 것

- Windows EXE 현재 소스 기준 용량(CI 아티팩트 실측 필요)
- Windows 실기 실행·한글 IME·우클릭 메뉴·고DPI
- 빌드 1회차가 서비스 재시작으로 중단돼 같은 명령을 다시 실행해 완료함(종료 코드 0 확인).
