import './devtools';
import * as React from 'react';
import * as JSX from 'react/jsx-runtime';
import * as Renderer from './renderer';
const g = globalThis as any;
g.__devModules = { react: React, jsx: JSX, renderer: Renderer };
g.__applyUpdate = (source: string) => {
  g.__updating = true;
  try {
    (0, eval)(source);
    g.__refresh.performReactRefresh();
    g.__updating = false;
    if (g.__pendingElement) Renderer.render(g.__pendingElement);
    g.__pendingElement = null;
    g.__flush();
  } finally { g.__updating = false; }
};
