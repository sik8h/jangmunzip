# jangmunzip-shell

장문집 Windows 셸 통합 모듈 (독립 크레이트, 의존성 없음).

- `registry_plan`: HKCU 우클릭 메뉴(압축하기/알아서 풀기)·파일 연결
  등록/해제 계획을 순수 데이터로 생성. 실제 레지스트리 쓰기 없음.
- `extract_smart`: "알아서 풀기" 대상 폴더 결정 규칙 7항 순수 로직.
- `registry_win` (Windows 전용): 계획을 HKCU 레지스트리에 적용.
  관리자 권한 불필요, UserChoice 미접근.

키·값 전체 목록은 [REGISTRY_KEYS.md](REGISTRY_KEYS.md) 참조.
설계 기준은 `jangmunzip-docs/WINDOWS_SHELL.md`.

```sh
cargo test -j2
cargo check --target x86_64-pc-windows-gnu -j2   # Windows 코드 컴파일 확인
```
