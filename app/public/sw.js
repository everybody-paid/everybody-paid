// The app itself is kept for a site without reception. Answers of the service are not: the pages keep those
// themselves, with their age, and nothing that signs or pays ever passes through a cache.
const SHELL = 'holdback-shell-v4';

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(SHELL).then(async (cache) => {
      const page = await fetch('/', { cache: 'reload' });
      await cache.put('/', page.clone());
      const found = [...(await page.text()).matchAll(/(?:src|href)="(\/[^"]+)"/g)].map((m) => m[1]);
      const list = await fetch('/shell.json').then((r) => r.json(), () => []);
      await cache.addAll([...new Set([...found, ...list])]);
      await self.skipWaiting();
    }),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys().then((names) => Promise.all(names.filter((n) => n !== SHELL).map((n) => caches.delete(n)))).then(() => self.clients.claim()),
  );
});

self.addEventListener('fetch', (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== location.origin || url.pathname.startsWith('/v1/')) return;
  if (request.mode === 'navigate') {
    // The newest page when the network answers, the kept one when it does not.
    event.respondWith(
      fetch(request).then(
        (answer) => {
          if (answer.ok) {
            const copy = answer.clone();
            event.waitUntil(caches.open(SHELL).then((c) => c.put('/', copy)));
          }
          return answer;
        },
        () => caches.match('/'),
      ),
    );
    return;
  }
  // Built files carry their content in the name, so a kept one never goes stale.
  event.respondWith(
    caches.match(request).then(
      (kept) =>
        kept ??
        fetch(request).then((answer) => {
          if (answer.ok) {
            const copy = answer.clone();
            event.waitUntil(caches.open(SHELL).then((c) => c.put(request, copy)));
          }
          return answer;
        }),
    ),
  );
});
