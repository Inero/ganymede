// A small native HTTP binding for JSON/text demos, shared by dev and production.
const g = globalThis as any;
let nextId = 0;
const pending = new Map<number, { resolve: (value: any) => void; reject: (error: Error) => void }>();
g.__completeFetch = (response: any) => {
  const request = pending.get(response.id);
  if (!request) return;
  pending.delete(response.id);
  if (response.error) { request.reject(new TypeError(response.error)); return; }
  let bodyUsed = false;
  const text = async () => {
    if (bodyUsed) throw new TypeError('Response body has already been consumed');
    bodyUsed = true;
    return response.body;
  };
  request.resolve({
    ok: response.status >= 200 && response.status < 300,
    status: response.status, statusText: response.statusText, url: response.url,
    headers: { get: (name: string) => response.headers[name.toLowerCase()] ?? null },
    get bodyUsed() { return bodyUsed; },
    text, json: async () => JSON.parse(await text()),
  });
};
g.fetch = (url: string, init: { method?: string; headers?: Record<string, string>; body?: unknown } = {}) => new Promise((resolve, reject) => {
  const method = (init.method ?? 'GET').toUpperCase();
  if (!['GET', 'HEAD'].includes(method) || init.body != null) { reject(new TypeError('This demo fetch supports GET/HEAD without a request body')); return; }
  const id = ++nextId;
  pending.set(id, { resolve, reject });
  try { g.__nativeFetch(JSON.stringify({ id, url: String(url), method, headers: init.headers ?? {} })); }
  catch (error) { pending.delete(id); reject(error); }
});
