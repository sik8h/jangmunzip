//! 장문집 Windows 셸 통합 모듈.
//!
//! 설계 기준: `~/workspace/jangmunzip-docs/WINDOWS_SHELL.md` (C레인, 2026-12-19)
//!
//! - [`registry_plan`]: HKCU 우클릭 메뉴·파일 연결 등록/해제 계획을 순수 데이터로
//!   만든다. 플랫폼 무관하게 테스트 가능하며, 실제 레지스트리 쓰기는 하지 않는다.
//! - [`extract_smart`]: "알아서 풀기" 대상 폴더 결정 규칙 7항의 순수 로직.
//! - `registry_win` (Windows 전용): 계획을 실제 HKCU 레지스트리에 적용한다.
//!   관리자 권한 불필요, UserChoice(기본 앱)는 건드리지 않는다.

pub mod extract_smart;
pub mod registry_plan;

#[cfg(windows)]
pub mod registry_win;
