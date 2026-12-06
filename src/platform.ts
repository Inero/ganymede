// The native worker pumps this queue between JS calls, including while idle.
import './fetch';
const g = globalThis as any;
g.self = g;
g.window = g;
g.navigator = { product: 'ReactNative' };
if (!g.performance) g.performance = { now: () => Date.now() };
let next = 0;
const queue = new Map<number, { fn: () => void; due: number; interval?: number }>();
g.setTimeout = (fn: (...args: any[]) => void, delay = 0, ...args: any[]) => {
  const id = ++next;
  queue.set(id, { fn: () => fn(...args), due: Date.now() + Math.max(0, Number(delay) || 0) });
  return id;
};
g.clearTimeout = (id: number) => queue.delete(id);
g.setInterval = (fn: () => void, delay = 0) => {
  const id = ++next;
  const interval = Math.max(1, Number(delay) || 0);
  queue.set(id, { fn, due: Date.now() + interval, interval });
  return id;
};
g.clearInterval = g.clearTimeout;
g.setImmediate = (fn: () => void) => g.setTimeout(fn, 0);
g.clearImmediate = g.clearTimeout;
g.queueMicrotask = (fn: () => void) => Promise.resolve().then(fn);
g.__flush = () => {
  let budget = 100;
  for (const [id, timer] of queue) {
    if (!budget--) break;
    if (timer.due > Date.now()) continue;
    if (timer.interval) timer.due = Date.now() + timer.interval;
    else queue.delete(id);
    timer.fn();
  }
};
