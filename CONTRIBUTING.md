# 기여 안내

장문집(JangmunZip)에 관심을 가져 주셔서 감사합니다.
장문집은 광고·계정·추적·네트워크 호출 없이, 설치 없이 단일 EXE로
실행되는 Windows용 압축 프로그램입니다. 소스 코드는 MIT 라이선스로
공개되어 있습니다.

## 먼저 읽어 주세요

- **보안 취약점**은 공개 이슈로 올리지 마세요.
  [SECURITY.md](SECURITY.md)의 비공개 신고 경로로 알려 주세요.
  재현 파일에 개인정보나 업무 자료를 넣지 마세요.
- 일반 버그와 기능 제안은
  [GitHub 이슈](https://github.com/sik8h/jangmunzip/issues)로 올려 주세요.
  버그 신고·기능 제안 양식이 준비되어 있습니다.
- 큰 변경(새 포맷, 새 화면, 의존성 추가)은 코드를 쓰기 전에
  이슈로 먼저 제안해 주세요. 방향이 맞지 않으면 작업이 버려질 수 있습니다.

## 받지 않는 변경

제품 원칙과 충돌하는 변경은 받지 않습니다.

- 광고·계정·추적·텔레메트리·네트워크 호출을 추가하는 변경
- ALZ·EGG·RAR로 새 압축 파일을 만드는 기능 (해당 포맷은 해제 전용)
- ESTsoft 해제 모듈, EGG 규격서 파일, UnRAR 소스를 포함하는 변경
- 자체 압축 포맷, 클라우드 동기화, 파일 관리자, 백신 검사,
  자동 업데이트 상주 기능
- 허용 라이선스(MIT / Apache-2.0 / BSD / zlib 계열)가 아닌
  의존성 추가

## 개발 환경

- Rust 안정판(stable) 툴체인 — `rustup` 설치를 권장합니다.
  워크스페이스는 edition 2021입니다.
- Windows 10/11이 1차 대상입니다. 코어·포맷 크레이트는
  Linux에서도 빌드·테스트할 수 있습니다.
- GUI는 Slint(소프트웨어 렌더러)를 씁니다. 별도 설치는 필요 없습니다.

저장소 구조는 다음과 같습니다.

| 경로 | 역할 |
|---|---|
| `crates/jangmunzip-app` | GUI 앱 (Slint) |
| `crates/jangmunzip-core` | 압축·해제 핵심 로직과 보안 검사 |
| `crates/jangmunzip-formats` | ZIP·7Z·RAR·TAR·ISO 등 포맷 처리 |
| `crates/jangmunzip-alz-egg` | ALZ·EGG 해제 |
| `crates/jangmunzip-azo` | AZO 압축 해제 (xunazo 포팅) |
| `crates/jangmunzip-lea` | LEA 암호 (표준 기반 자체 구현) |
| `crates/jangmunzip-shell` | Windows 우클릭 메뉴·파일 연결 |
| `fixtures/` | 테스트용 압축 파일 샘플 |
| `fuzz/` | 퍼징 하네스 |
| `vendor/` | 용량 절감을 위한 의존성 패치본 |

## 빌드와 테스트

```sh
# ALZ/EGG 테스트 픽스처 내려받기 (최초 1회, 큰 샘플만 별도 다운로드)
bash fixtures/fetch-fixtures.sh        # Windows: fixtures\fetch-fixtures.ps1

# 전체 테스트
cargo test --locked

# 릴리스 빌드
cargo build --release --locked
```

- 릴리스 프로필은 단일 EXE 용량 목표(10MB 이하)에 맞춰
  fat LTO·`opt-level = "z"`로 설정되어 있어 빌드가 느리고
  메모리를 많이 씁니다. 작은 장비에서는 `cargo build --release -j2`처럼
  병렬도를 낮춰 주세요.
- 용량이 늘어나는 변경은 변경 전후 EXE 실측 크기를
  PR 설명에 함께 적어 주세요.
- `vendor/`의 패치본은 Slint 등 의존성에서 쓰지 않는 기능을
  제거한 것입니다. 의존성을 올릴 때는 패치가 여전히 적용되는지
  확인해 주세요. Slint 버전은 패치 때문에 고정되어 있습니다.

## 병렬 테스트와 임시 폴더 용량

테스트는 임시 폴더에 샘플 압축 파일을 풀고, 분할 볼륨과
압축 폭탄 상한 검사용 큰 파일을 만듭니다. `cargo test`를
여러 개 동시에 돌리거나(여러 체크아웃·여러 작업 세션·CI
병렬 작업) 테스트 스레드가 많으면 임시 폴더 용량이
부족해질 수 있습니다. 특히 Linux의 `/tmp`는 메모리 기반
tmpfs인 경우가 많아 크기가 작습니다.

증상은 다음과 같습니다.

- `No space left on device (os error 28)` 오류
- 샘플 파일이 중간에 잘린 것처럼 보이는 파싱 오류
  (예: `truncated archive`) — 코드 문제가 아니라 쓰기가
  실패한 것일 수 있습니다

이때는 임시 폴더를 디스크 기반 경로로 돌려 주세요.
Rust 표준 라이브러리는 Unix에서 `TMPDIR` 환경 변수를
따릅니다.

```sh
mkdir -p ~/tmp-jmz
TMPDIR=~/tmp-jmz cargo test --locked
```

Windows에서는 `TEMP` 환경 변수를 같은 방식으로 바꿉니다.

```powershell
$env:TEMP = "$HOME\tmp-jmz"
cargo test --locked
```

병렬로 돌릴 때는 실행마다 서로 다른 `TMPDIR`을 쓰면
충돌과 용량 경합을 함께 피할 수 있습니다. 그래도
부족하면 테스트 스레드 수를 줄이거나
(`cargo test --locked -- --test-threads=2`) 테스트를
순서대로 실행해 주세요. 실패가 나면 먼저
`df -h /tmp`로 남은 용량을 확인하고, 이전 실행이 남긴
임시 폴더를 정리한 뒤 다시 돌려 보세요.

## 코드 작성 규칙

- 버그 수정은 재현 테스트를 먼저 추가하고, 수정 후 통과를
  확인해 주세요. 검사를 통과시키려고 검사를 지우거나
  완화하지 마세요.
- 해제 경로는 보안 검사를 우회하면 안 됩니다. 경로 탈출,
  심볼릭 링크 경유 쓰기, 압축 폭탄 상한, ADS·예약 이름 차단,
  덮어쓰기 확인, MoTW 전파는 [SECURITY.md](SECURITY.md)에
  정리된 동작을 유지해야 합니다.
- 새 의존성을 추가하면
  [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)에 고지를
  함께 넣어 주세요.
- 압축 파일 샘플을 이슈나 PR에 올릴 때는 개인정보가 없는
  파일만 올려 주세요. 암호가 걸린 파일은 비밀번호를
  공개 글에 함께 적지 마세요.
- `cargo fmt`와 `cargo clippy` 경고를 확인해 주세요.

## Pull Request

1. 저장소를 포크하고 작업 브랜치를 만드세요.
2. 변경 범위는 한 가지 주제로 좁혀 주세요.
3. PR 설명에 다음을 적어 주세요.
   - 무엇을, 왜 바꿨는지
   - `cargo test --locked` 결과 (통과 개수)
   - 화면이 바뀌면 캡처, 용량이 바뀌면 EXE 실측 크기
4. CI(Windows·Linux 테스트)가 통과해야 합니다.

## 라이선스

기여한 코드는 MIT 라이선스로 배포되는 것에 동의한 것으로 봅니다.
