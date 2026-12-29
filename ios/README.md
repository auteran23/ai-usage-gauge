# iPhone Scriptable 홈화면 위젯 설치 가이드

연 $99 Apple 개발자 계정 없이, [Scriptable](https://apps.apple.com/app/scriptable/id1405459188) 앱 하나로 AI Usage Gauge를 아이폰 홈화면에 띄울 수 있습니다.

## 준비물

- App Store에서 **Scriptable** 앱 설치 (무료)
- Windows 위젯 설정(⚙)에서 등록한 Secret Gist ID
- `gist` 권한만 있는 GitHub Personal Access Token (PAT)

## 1. 스크립트 추가

1. 이 저장소의 `ios/scriptable-widget.js` 내용을 아이폰으로 옮깁니다. 가장 쉬운 방법:
   - iCloud Drive의 `Scriptable` 폴더(앱을 한 번 실행하면 자동 생성됨)에 이 파일을 복사한다, **또는**
   - Scriptable 앱 안에서 `+` 버튼으로 새 스크립트를 만들고 파일 내용을 그대로 붙여넣는다.
2. 스크립트 이름을 `AI Usage Gauge`로 저장합니다.
3. Scriptable 앱 안에서 스크립트를 한 번 직접 실행합니다. 최초 1회만 팝업창이 뜨며 Gist ID와 GitHub PAT을 입력받습니다.
   - 입력값은 스크립트 코드가 아니라 **iOS Keychain**에만 저장됩니다. 스크립트 파일 자체에는 토큰이 전혀 남지 않으므로, 이 `.js` 파일을 iCloud에 두거나 다른 사람과 공유해도 토큰이 함께 노출되지 않습니다.
   - 값을 잘못 입력했거나 토큰을 바꿔야 하면, Scriptable 앱에서 스크립트를 길게 눌러 iOS 설정 앱의 **키체인 접근**을 통해 재설정하거나, 아래 "문제 해결"을 참고하세요.

## 2. 홈화면 위젯 추가

1. 홈화면에서 길게 눌러 `+` (위젯 추가) → **Scriptable** 검색
2. **Small** 또는 **Medium** 크기 선택 후 홈화면에 배치
3. 위젯을 길게 눌러 **위젯 편집** → `Script`에서 `AI Usage Gauge` 선택
4. `When Interacting` 옵션은 기본값(**Run Script**) 유지를 권장합니다.

## 3. 동작 확인

- **Small**: 3사 중 가장 급한(사용률이 가장 높은) 1개가 크게 강조되고, 나머지 2개는 미니 막대로 표시됩니다.
- **Medium**: 3사가 나란히 카드 3개로 표시됩니다.
- 마지막 수집 시각(`collected_at`)이 **15분**을 넘으면 상단에 `⚠ Stale` 배지가 뜹니다. Windows 위젯이 꺼져 있거나 네트워크가 끊긴 상태라는 뜻입니다.
- 로그인 필요/오류 상태인 서비스는 카드에 "로그인 필요" 또는 "오류"로만 표시됩니다(상세 원인은 Windows 위젯에서만 확인 가능 — 클라우드에는 원본 에러 메시지를 전송하지 않습니다).

## 4. 새로고침 주기

- Scriptable 위젯은 iOS가 배터리 상황에 따라 **15분~1시간 간격**으로만 백그라운드 갱신을 허용합니다. 이는 iOS 시스템 제약이며 스크립트로 더 빠르게 강제할 수 없습니다.
- 즉시 최신값이 필요하면 Scriptable 앱에서 스크립트를 직접 실행하세요.

## 문제 해결

| 증상 | 원인 | 조치 |
|---|---|---|
| "불러오기 실패" 표시 | Gist ID/PAT 오타, PAT 만료, PAT에 `gist` 권한 없음 | Scriptable 앱에서 스크립트를 삭제 후 다시 추가해 설정 팝업을 다시 띄우거나, Windows 위젯 설정(⚙)에서 Gist ID·PAT 재확인 |
| 항상 "⚠ Stale" | Windows PC가 꺼져 있거나 위젯이 종료됨, iPhone 연동 토글이 꺼져 있음 | Windows 위젯 실행 + 설정에서 iPhone 연동 켜기 |
| 특정 서비스만 "로그인 필요" | 해당 CLI(`claude`/`codex`/`agy`) 세션 만료 | 해당 PC에서 다시 로그인 |
