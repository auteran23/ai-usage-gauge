# PWA 모바일 대시보드 (GitHub Pages)

Tauri 데스크톱 위젯과 같은 게이지 UI를 모바일 풀스크린 페이지로 재구성한 React PWA입니다.
GitHub Secret Gist(`usage-snapshot.json`)를 브라우저에서 GitHub API로 직접 fetch합니다.
**Gist ID / GitHub PAT는 빌드에 내장하지 않고**, 최초 접속 시 입력받아 이 기기의
`localStorage`에만 저장합니다 (정적 사이트로 배포되므로 번들에 토큰을 넣으면 사이트 URL을
아는 모두가 볼 수 있기 때문입니다).

## 로컬에서 빌드 확인

저장소 루트에서:

```powershell
cd pwa
npm install
npm run build
npm run preview
```

## GitHub Pages 배포

이 저장소를 GitHub에 올리고 `gh-pages` 브랜치에 `pwa/dist`의 내용만 푸시하면
`https://<깃허브계정>.github.io/ai-usage-gauge/`로 서비스됩니다 (프로젝트 페이지라
서브경로로 배포되므로 `vite.config.ts`의 `base: "/ai-usage-gauge/"` 설정이 필요합니다 —
저장소 이름을 바꾸면 이 값도 함께 바꿔야 합니다).

```powershell
cd pwa
npm run build
```

그 뒤 저장소 루트에서 `dist/` 폴더 내용만 `gh-pages` 브랜치로 푸시하고, GitHub 저장소의
**Settings → Pages**에서 Source를 `gh-pages` 브랜치로 지정하면 배포가 끝납니다.

## 아이폰에서 홈 화면에 추가

1. Safari로 GitHub Pages URL 접속
2. 최초 1회 **Secret Gist ID + GitHub PAT**(`gist` 권한만) 입력 (설정 화면, 이 기기에만 저장됨)
3. 공유 버튼 → "홈 화면에 추가"
4. 이후 홈 화면 아이콘으로 열면 standalone 모드(주소창 없음)로 실행됩니다.

## 구현 메모

- **Stale-while-revalidate**: 마지막 스냅샷을 `localStorage`에 캐시해 재실행 시 0ms로 먼저 그리고, 그 직후 네트워크로 최신값을 받아 교체합니다.
- **자동 갱신 트리거**: 네이티브 pull-to-refresh가 동작하지 않는 standalone 모드를 위해 `visibilitychange`/`focus` 이벤트에서 자동 재조회하고, 상단 새로고침 버튼(44×44pt 이상)과 경량 터치 pull-to-refresh를 함께 제공합니다.
- **반응형 레이아웃**: 640px 미만은 1열 세로 스택, 768px 이상은 3열 그리드로 전환됩니다.
- **Safe Area**: `env(safe-area-inset-top/bottom)`로 노치/다이내믹 아일랜드와 하단 홈 바를 침범하지 않습니다.
