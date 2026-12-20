# 접근성·고DPI 점검 (2026-12-20)

대상: `crates/jangmunzip-app/ui/main.slint`, `crates/jangmunzip-app/src/main.rs`
기준: WCAG 2.1 AA (일반 텍스트 대비 4.5:1, 큰 텍스트 3:1), 키보드만으로 전 기능 도달 가능 여부.

## 1. 대비 실측 (상대 휘도 계산)

| 조합 | 수정 전 | 판정 | 수정 후 |
|---|---:|---|---:|
| 라이트 faint(#9ca3af)/bg | 2.45:1 | 실패 | faint #646b78 → bg 5.18:1, panel 4.83:1 |
| 라이트 muted(#6b7280)/panel | 4.35:1 | 실패 | muted #565e6c → panel 5.89:1, seg-bg 5.58:1 |
| 라이트 muted/seg-bg (비선택 탭) | 4.13:1 | 실패 | 5.58:1 |
| 다크 accent(#c2453a)/bg (오류 문구 12px) | 3.34:1 | 실패 | badge-text 사용 → 다크 8.34:1, 라이트 5.76:1 |
| 라이트 text/bg | 14.18:1 | 통과 | 유지 |
| 라이트 badge-text/badge-bg | 5.36:1 | 통과 | 유지 |
| 흰 글자/accent 버튼 | 라이트 5.97:1, 다크 4.99:1 | 통과 | 유지 |
| 다크 text/bg, muted/bg, faint/bg | 13.48 / 6.34 / 5.20:1 | 통과 | 유지 |
| 드래그 안내 18px 굵게 accent/bg | 라이트 5.76, 다크 3.34:1 | 큰 텍스트 기준 통과 | 유지 |

faint는 열 머리글·자리표시자·힌트 문구에 쓰여 2.45:1이면 사실상 읽기 어려웠다.
muted와 faint의 명도 차이는 줄었지만 위계는 글자 굵기·크기로 구분된다.

## 2. 글자 크기

- 기본 13px, 본문 최소 12px. 열 머리글과 배지가 11px이라 12px로 올렸다.
- 파일 종류 아이콘 글자 10px는 장식성 표지라 유지 (파일명 자체는 13px).
- 창 최소 크기 640×440, 기본 880×600. 시스템 글자 크기 설정(Windows 텍스트 배율)은
  Slint가 반영하지 않는다 — 미확인·후속 과제.

## 3. 키보드 탐색 (수정 전: 불가 → 수정 후: 가능)

수정 전에는 Btn·SegItem·CheckBox가 TouchArea뿐이라 Tab 포커스가 닿지 않았고,
Enter/Space 실행도, 포커스 표시도 없었다. 마우스 없이 압축·해제를 할 수 없는 상태였다.

- Btn·SegItem·CheckBox에 FocusScope 추가: Tab 이동, Enter/Space 실행,
  포커스 시 accent 2px 테두리 표시.
- `accessible-role`(button/checkbox)과 `accessible-label`/`accessible-checked` 지정.
  단, 화면 낭독기 실제 연동은 Slint 백엔드(AccessKit) 활성화 여부와 Windows 실기
  확인이 남아 있다 — 미확인.
- TextInput 5곳(검색·파일 이름·비밀번호 3곳): 포커스 시 테두리를 accent로 표시.
  비밀번호 입력은 기존에도 Enter 제출(accepted)이 있었다.
- 남은 것: Esc로 다이얼로그 닫기, 목록 화살표 키 이동·Space 선택, 다이얼로그 열릴 때
  첫 요소 자동 포커스, 포커스 가두기(focus trap). 후속 레인 과제.

## 4. 고DPI 배율

- Slint의 px는 논리 픽셀이라 winit 백엔드가 OS 배율(125%·150%·200%)을 적용해
  창·글자·간격이 함께 커진다. 고정 픽셀 레이아웃이 아니라 배율에 비례한다.
- 별도 DPI 매니페스트 없음: winit가 프로세스 DPI 인식을 설정하는 방식이라
  매니페스트 없이도 흐릿한 확대가 아닌 실제 배율 렌더링이 기대되나,
  Windows 실기(125%/150%/200%, 모니터 간 이동)에서 미확인.
- 아이콘·인장은 벡터 도형+텍스트라 배율에서 깨지지 않는다. 래스터 이미지 없음.
- 최소 창 크기 640×440 논리 픽셀은 200% 배율에서 물리 1280×880이라
  작은 화면에서는 창이 화면을 넘을 수 있다 — 실기 확인 후 조정 검토.

## 5. 수정 파일

- `crates/jangmunzip-app/ui/main.slint` 1개 (색상 2종, 오류 문구 색, 포커스 3종,
  입력 테두리 5곳, 11px→12px)
