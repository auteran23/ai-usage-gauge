# AI Usage Gauge

Claude Code / Codex CLI / Antigravity(`agy`) 3사 구독 사용량을 보여주는 Windows 바탕화면 위젯과
iPhone 연동(Scriptable 홈화면 위젯 + PWA 대시보드) 세트입니다.

## 구성

| 경로 | 내용 |
|---|---|
| `src/`, `src-tauri/` | Tauri v2 데스크톱 위젯 (Rust + React/TS) |
| `pwa/` | iPhone용 React PWA 대시보드 (GitHub Pages 배포) |
| `ios/scriptable-widget.js` | iPhone 홈화면 위젯 (Scriptable 앱용 스크립트) |
| `docs/` | 설계·진행 기록 (`PROGRESS.md`가 최신 현황) |

## 동작 방식

1. 데스크톱 위젯이 5분마다 3사 사용량을 로컬에서 수집·표시.
2. "iPhone 연동"을 켜면 집계 수치만 GitHub Secret Gist(`usage-snapshot.json`)에 업로드
   (토큰·이메일·원본 로그는 어떤 경로로도 전송하지 않음, Zero-Secret 원칙).
3. iPhone의 Scriptable 위젯과 PWA가 같은 Gist를 읽어 화면에 표시.

설정 방법은 [`ios/README.md`](./ios/README.md)(Scriptable 위젯 설치)와
[`pwa/README.md`](./pwa/README.md)(PWA 빌드·배포)를 참고하세요.
