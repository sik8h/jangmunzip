# EGG LEA 모드 파라미터 메모 (통합 단계용)

출처: `~/workspace/jangmunzip-spike-alz-egg/REPORT.md` (B레인 실증 보고)만 사용.
EggDotNet LEA 코드는 출처 고지가 없어 참조하지 않았다.

## 확인된 것 (보고서 기준)

- EGG는 LEA-128/256 암호를 지원한다 (EggDotNet 0.0.9 추가).
- HMAC 검증이 있다 (EggDotNet 0.3.0+). AES 쪽은 PBKDF2-HMAC-SHA1 1000회·CTR·
  HMAC-SHA1 검증으로 명시됐으나, LEA 쪽 파라미터는 보고서에 명시 없음.
- 솔리드+암호 조합은 코드 경로가 없다.
- 픽스처: `lorem_long_store_lea128/256`, `test_lea128/256_store.egg`
  (프로토타입 미구현으로 파싱·방식 판별까지만 확인, 해제 미확인).
- ALZ는 LEA 미지원.

## 미확인 (통합 단계에서 픽스처 실측으로 확정할 것)

- 키 유도: 솔트 길이, PBKDF2 반복 횟수, 해시 종류 (AES와 같은지 여부)
- 비밀번호 검증값(PV) 길이와 위치
- 운용 모드: CTR인지, 카운터 초기값·증가 방식(리틀/빅 엔디언, 자리올림 범위)
- HMAC 종류·길이·검증 범위, 인증 태그 위치
- 암호화 대상이 압축 전/후 데이터인지 (픽스처 이름상 store 방식과 조합 확인됨)

## 이 크레이트가 제공하는 것

- `Lea::new_128 / new_192 / new_256`, `encrypt_block / decrypt_block`
  (KS X 3246 공식 테스트 벡터 대조 완료)
- `apply_ctr_le`: 리틀 엔디언 카운터 CTR 헬퍼. EGG 실제 카운터 구성이
  확정되면 그에 맞춰 조정하거나 교체할 것.
