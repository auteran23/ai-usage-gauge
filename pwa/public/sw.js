// 최소 서비스워커: 앱 셸(정적 자산)만 캐싱한다. /snapshot API 응답은 캐싱하지 않는다
// (항상 최신 사용량을 받아야 하고, Authorization 헤더가 포함된 요청을 캐시에 남기지 않기 위함).
const CACHE_NAME = "ai-usage-gauge-shell-v1";

self.addEventListener("install", (event) => {
  self.skipWaiting();
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches.keys().then((keys) =>
      Promise.all(keys.filter((key) => key !== CACHE_NAME).map((key) => caches.delete(key))),
    ),
  );
  self.clients.claim();
});

self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== "GET" || url.pathname.startsWith("/snapshot")) {
    return; // API 요청은 네트워크로만 처리
  }

  event.respondWith(
    caches.open(CACHE_NAME).then(async (cache) => {
      const cached = await cache.match(event.request);
      const networkFetch = fetch(event.request)
        .then((response) => {
          if (response.ok) cache.put(event.request, response.clone());
          return response;
        })
        .catch(() => cached);
      return cached || networkFetch;
    }),
  );
});
