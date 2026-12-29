// AI Usage Gauge — iOS Scriptable 홈화면 위젯
//
// Scriptable 런타임(ListWidget API)만 사용하는 순수 JavaScript 파일입니다.
// 외부 라이브러리/번들러를 사용하지 않습니다.
//
// 최초 1회 실행 시 Secret Gist ID와 GitHub PAT(gist 권한)을 물어보고 iOS Keychain에 저장합니다.
// 토큰을 스크립트 코드에 평문으로 남기지 않습니다. 설치 방법은 ios/README.md를 참고하세요.

const KEYCHAIN_GIST_ID_KEY = "ai_usage_gauge_gist_id";
const KEYCHAIN_TOKEN_KEY = "ai_usage_gauge_github_pat";
const GIST_FILENAME = "usage-snapshot.json";
const STALE_THRESHOLD_MINUTES = 15;

const PROVIDER_META = {
  anthropic: { name: "Claude", dotColor: new Color("#D97757") },
  openai: { name: "Codex", dotColor: new Color("#74AA9C") },
  google: { name: "Gemini", dotColor: new Color("#4285F4") },
};

const COLOR_OK = { light: new Color("#2563EB"), dark: new Color("#60A5FA") }; // 0~59%
const COLOR_WARN = { light: new Color("#D97706"), dark: new Color("#FBBF24") }; // 60~84%
const COLOR_DANGER = { light: new Color("#DC2626"), dark: new Color("#F87171") }; // 85%+
const COLOR_STALE_TRACK = new Color("#8E8E93", 0.25);

function dynamicColor(pair) {
  return Color.dynamic(pair.light, pair.dark);
}

function levelColor(usedPercent) {
  if (usedPercent >= 85) return dynamicColor(COLOR_DANGER);
  if (usedPercent >= 60) return dynamicColor(COLOR_WARN);
  return dynamicColor(COLOR_OK);
}

function minutesSince(isoString) {
  const then = new Date(isoString).getTime();
  if (Number.isNaN(then)) return Infinity;
  return (Date.now() - then) / 60000;
}

function formatCountdown(resetsAtIso) {
  if (!resetsAtIso) return "—";
  const diffMs = new Date(resetsAtIso).getTime() - Date.now();
  if (Number.isNaN(diffMs)) return "—";
  if (diffMs <= 0) return "곧 리셋";

  const totalMinutes = Math.floor(diffMs / 60000);
  const days = Math.floor(totalMinutes / (60 * 24));
  const hours = Math.floor((totalMinutes % (60 * 24)) / 60);
  const minutes = totalMinutes % 60;

  if (days > 0) return `${days}d ${hours}h`;
  if (hours > 0) return `${hours}h ${minutes}m`;
  return `${minutes}m`;
}

// 서비스가 보고하는 윈도우 중 "더 급한" 쪽(used_percent가 더 높은 쪽)을 고른다.
// Phase 1 데스크톱 위젯과 동일한 우선순위 철학을 그대로 따른다.
function pickPriorityWindow(account) {
  if (!account.windows || account.windows.length === 0) return null;
  return account.windows.reduce((a, b) => (b.used_percent > a.used_percent ? b : a));
}

function secondaryWindows(account, priorityWindow) {
  if (!account.windows) return [];
  return account.windows.filter((w) => w.id !== priorityWindow.id);
}

// Gist ID / GitHub PAT은 스크립트 코드가 아니라 iOS Keychain에만 저장한다.
// (스크립트 파일을 iCloud나 깃 저장소에 공유해도 토큰이 함께 노출되지 않도록 하기 위함)
async function ensureConfig() {
  let gistId = Keychain.contains(KEYCHAIN_GIST_ID_KEY) ? Keychain.get(KEYCHAIN_GIST_ID_KEY) : null;
  let pat = Keychain.contains(KEYCHAIN_TOKEN_KEY) ? Keychain.get(KEYCHAIN_TOKEN_KEY) : null;

  if (!gistId || !pat) {
    const alert = new Alert();
    alert.title = "AI Usage Gauge 설정";
    alert.message = "Windows 위젯에 등록한 Secret Gist ID와 GitHub PAT(gist 권한)을 입력하세요 (최초 1회만).";
    alert.addTextField("Gist ID", gistId || "");
    alert.addSecureTextField("GitHub PAT", "");
    alert.addAction("저장");
    await alert.presentAlert();
    gistId = alert.textFieldValue(0).trim();
    pat = alert.textFieldValue(1).trim();
    Keychain.set(KEYCHAIN_GIST_ID_KEY, gistId);
    Keychain.set(KEYCHAIN_TOKEN_KEY, pat);
  }

  return { gistId, pat };
}

async function fetchSnapshot(gistId, pat) {
  const req = new Request(`https://api.github.com/gists/${encodeURIComponent(gistId)}`);
  req.headers = {
    Accept: "application/vnd.github+json",
    Authorization: `Bearer ${pat}`,
  };
  req.timeoutInterval = 10;
  const gist = await req.loadJSON();
  const file = gist.files && gist.files[GIST_FILENAME];
  if (!file || typeof file.content !== "string") {
    throw new Error(`Gist에 ${GIST_FILENAME} 파일이 없습니다`);
  }
  return JSON.parse(file.content);
}

// 가로 게이지 바를 DrawContext 이미지로 그린다. 텍스트는 여기 넣지 않는다
// (OS 다크모드 전환 시 DrawContext 이미지는 자동 반전되지 않기 때문).
function drawGaugeBar(widthPt, heightPt, usedPercent, barColor) {
  const dc = new DrawContext();
  dc.size = new Size(widthPt, heightPt);
  dc.opaque = false;
  dc.respectScreenScale = true;

  const trackPath = new Path();
  trackPath.addRoundedRect(new Rect(0, 0, widthPt, heightPt), heightPt / 2, heightPt / 2);
  dc.addPath(trackPath);
  dc.setFillColor(COLOR_STALE_TRACK);
  dc.fillPath();

  const fillWidth = Math.max(heightPt, (Math.min(100, Math.max(0, usedPercent)) / 100) * widthPt);
  const fillPath = new Path();
  fillPath.addRoundedRect(new Rect(0, 0, fillWidth, heightPt), heightPt / 2, heightPt / 2);
  dc.addPath(fillPath);
  dc.setFillColor(barColor);
  dc.fillPath();

  return dc.getImage();
}

function addStaleHeader(container, collectedAt) {
  const staleMinutes = minutesSince(collectedAt);
  const row = container.addStack();
  row.layoutHorizontally();
  row.centerAlignContent();

  const title = row.addText("AI Usage");
  title.font = Font.semiboldSystemFont(11);
  title.textColor = Color.dynamic(new Color("#3C3C43", 0.6), new Color("#EBEBF5", 0.6));

  row.addSpacer();

  if (staleMinutes > STALE_THRESHOLD_MINUTES) {
    const badge = row.addText(`⚠ Stale · ${Math.floor(staleMinutes)}m`);
    badge.font = Font.semiboldSystemFont(9);
    badge.textColor = dynamicColor(COLOR_WARN);
  } else {
    const fresh = row.addText(`${Math.floor(staleMinutes)}m 전`);
    fresh.font = Font.systemFont(9);
    fresh.textColor = Color.dynamic(new Color("#3C3C43", 0.4), new Color("#EBEBF5", 0.4));
  }
}

// ===== Small 위젯: Hero(가장 급한 1개) + 미니 행 2개 =====
function buildSmallWidget(widget, snapshot) {
  const accounts = snapshot.accounts.filter((a) => a.status === "ok" && a.windows.length > 0);
  if (accounts.length === 0) {
    widget.addText("데이터 없음").font = Font.systemFont(12);
    return;
  }

  const withPriority = accounts.map((a) => ({ account: a, priority: pickPriorityWindow(a) }));
  withPriority.sort((x, y) => y.priority.used_percent - x.priority.used_percent);
  const [hero, ...rest] = withPriority;

  addStaleHeader(widget, snapshot.collected_at);
  widget.addSpacer(6);

  const heroColor = levelColor(hero.priority.used_percent);
  const heroRow = widget.addStack();
  heroRow.layoutHorizontally();
  heroRow.centerAlignContent();

  const heroDot = heroRow.addText("●");
  heroDot.font = Font.systemFont(10);
  heroDot.textColor = PROVIDER_META[hero.account.provider]?.dotColor ?? Color.gray();
  heroRow.addSpacer(4);

  const heroName = heroRow.addText(`${PROVIDER_META[hero.account.provider]?.name ?? hero.account.product}  [${hero.priority.label}]`);
  heroName.font = Font.semiboldSystemFont(12);
  heroRow.addSpacer();

  const heroPct = heroRow.addText(`${Math.round(hero.priority.used_percent)}%`);
  heroPct.font = Font.boldRoundedSystemFont(19);
  heroPct.textColor = heroColor;

  widget.addSpacer(3);
  const heroBar = widget.addImage(drawGaugeBar(132, 10, hero.priority.used_percent, heroColor));
  heroBar.imageSize = new Size(132, 10);

  widget.addSpacer(2);
  const heroReset = widget.addText(`⏱ ${formatCountdown(hero.priority.resets_at)}`);
  heroReset.font = Font.systemFont(10);
  heroReset.textColor = Color.dynamic(new Color("#3C3C43", 0.6), new Color("#EBEBF5", 0.6));

  widget.addSpacer(8);

  for (const { account, priority } of rest.slice(0, 2)) {
    const miniRow = widget.addStack();
    miniRow.layoutHorizontally();
    miniRow.centerAlignContent();

    const dot = miniRow.addText("●");
    dot.font = Font.systemFont(9);
    dot.textColor = PROVIDER_META[account.provider]?.dotColor ?? Color.gray();
    miniRow.addSpacer(4);

    const name = miniRow.addText(PROVIDER_META[account.provider]?.name ?? account.product);
    name.font = Font.mediumSystemFont(10);
    miniRow.addSpacer();

    const barImage = miniRow.addImage(drawGaugeBar(52, 6, priority.used_percent, levelColor(priority.used_percent)));
    barImage.imageSize = new Size(52, 6);
    miniRow.addSpacer(6);

    const pct = miniRow.addText(`${Math.round(priority.used_percent)}%`);
    pct.font = Font.systemFont(10);

    widget.addSpacer(4);
  }
}

// ===== Medium 위젯: 상단 상태바 + 3열 카드 그리드 =====
function buildMediumWidget(widget, snapshot) {
  addStaleHeader(widget, snapshot.collected_at);
  widget.addSpacer(8);

  const row = widget.addStack();
  row.layoutHorizontally();

  const accounts = [...snapshot.accounts];
  const order = ["anthropic", "openai", "google"];
  accounts.sort((a, b) => order.indexOf(a.provider) - order.indexOf(b.provider));

  accounts.forEach((account, index) => {
    const card = row.addStack();
    card.layoutVertically();
    card.setPadding(6, 8, 6, 8);
    card.cornerRadius = 10;
    card.backgroundColor = Color.dynamic(new Color("#FFFFFF"), new Color("#2C2C2E"));

    if (account.status !== "ok" || !account.windows || account.windows.length === 0) {
      const name = card.addText(PROVIDER_META[account.provider]?.name ?? account.provider);
      name.font = Font.semiboldSystemFont(11);
      card.addSpacer(4);
      const status = card.addText(account.status === "auth_required" ? "로그인 필요" : "오류");
      status.font = Font.systemFont(10);
      status.textColor = dynamicColor(COLOR_WARN);
    } else {
      const priority = pickPriorityWindow(account);
      const secondary = secondaryWindows(account, priority)[0];
      const color = levelColor(priority.used_percent);

      const nameRow = card.addStack();
      nameRow.layoutHorizontally();
      nameRow.centerAlignContent();
      const dot = nameRow.addText("●");
      dot.font = Font.systemFont(8);
      dot.textColor = PROVIDER_META[account.provider]?.dotColor ?? Color.gray();
      nameRow.addSpacer(3);
      const name = nameRow.addText(PROVIDER_META[account.provider]?.name ?? account.product);
      name.font = Font.semiboldSystemFont(11);

      card.addSpacer(4);

      const pctRow = card.addStack();
      pctRow.layoutHorizontally();
      pctRow.centerAlignContent();
      const pct = pctRow.addText(`${Math.round(priority.used_percent)}%`);
      pct.font = Font.boldRoundedSystemFont(17);
      pct.textColor = color;
      pctRow.addSpacer();
      const tag = pctRow.addText(priority.label);
      tag.font = Font.systemFont(9);
      tag.textColor = Color.dynamic(new Color("#3C3C43", 0.5), new Color("#EBEBF5", 0.5));

      card.addSpacer(4);
      const barImage = card.addImage(drawGaugeBar(92, 6, priority.used_percent, color));
      barImage.imageSize = new Size(92, 6);

      card.addSpacer(4);
      const reset = card.addText(`⏱ ${formatCountdown(priority.resets_at)}`);
      reset.font = Font.systemFont(9);
      reset.textColor = Color.dynamic(new Color("#3C3C43", 0.6), new Color("#EBEBF5", 0.6));

      if (secondary) {
        card.addSpacer(3);
        const secondaryText = card.addText(`${secondary.label}: ${Math.round(secondary.used_percent)}%`);
        secondaryText.font = Font.systemFont(9);
        secondaryText.textColor = Color.dynamic(new Color("#3C3C43", 0.45), new Color("#EBEBF5", 0.45));
      }
    }

    if (index < accounts.length - 1) row.addSpacer(6);
  });
}

async function run() {
  const { gistId, pat } = await ensureConfig();

  const widget = new ListWidget();
  widget.backgroundColor = Color.dynamic(new Color("#F2F2F7"), new Color("#1C1C1E"));
  widget.setPadding(10, 12, 10, 12);

  try {
    const snapshot = await fetchSnapshot(gistId, pat);
    const family = config.widgetFamily ?? "small";

    if (family === "medium") {
      buildMediumWidget(widget, snapshot);
    } else {
      buildSmallWidget(widget, snapshot);
    }

    // iOS가 15~60분 주기로만 갱신을 허용하므로, 다음 갱신을 20분 뒤로 요청한다.
    widget.refreshAfterDate = new Date(Date.now() + 20 * 60 * 1000);
  } catch (error) {
    const errorText = widget.addText("불러오기 실패");
    errorText.font = Font.semiboldSystemFont(12);
    errorText.textColor = dynamicColor(COLOR_DANGER);
    widget.addSpacer(4);
    const detail = widget.addText(String(error));
    detail.font = Font.systemFont(9);
    detail.textColor = Color.dynamic(new Color("#3C3C43", 0.5), new Color("#EBEBF5", 0.5));
    widget.refreshAfterDate = new Date(Date.now() + 15 * 60 * 1000);
  }

  if (config.runsInWidget) {
    Script.setWidget(widget);
  } else {
    await widget.presentSmall();
  }
  Script.complete();
}

await run();
