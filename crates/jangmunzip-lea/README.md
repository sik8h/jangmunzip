# jangmunzip-lea

LEA 블록 암호(KS X 3246 / ISO/IEC 29192-2)의 자체 구현. 장문집 EGG LEA
해제용 독립 크레이트.

- LEA-128/192/256, 128비트 블록, 의존성 0개, unsafe 금지
- 표준 규격 수식만으로 작성 (기존 구현 참조 없음)
- 공식 테스트 벡터로 암호화·복호화 대조 완료

EGG LEA 모드 파라미터 현황은 [EGG_LEA_NOTES.md](EGG_LEA_NOTES.md) 참조.

```sh
cargo test -j2
```
