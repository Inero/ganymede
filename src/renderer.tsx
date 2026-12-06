import './platform';
import React from 'react';
import Reconciler from 'react-reconciler';
const g = globalThis as any;
type Node = { id: number; type: string; props: any; children: Node[] };
let id = 0;
const root: Node = { id: 0, type: 'view', props: {}, children: [] };
let callbacks = new Map<number, () => void>();
function publish() {
  const next = new Map<number, () => void>();
  function encode(n: Node): any {
    if (n.props.onClick) next.set(n.id, n.props.onClick);
    return { id: n.id, type: n.type, text: n.props.text ?? '', children: n.children.map(encode) };
  }
  g.__tree = JSON.stringify(encode(root)); callbacks = next;
}
function append(parent: Node, child: Node) { parent.children = parent.children.filter(x => x !== child); parent.children.push(child); }
function remove(parent: Node, child: Node) { parent.children = parent.children.filter(x => x !== child); }
function insert(parent: Node, child: Node, before: Node) { remove(parent, child); parent.children.splice(parent.children.indexOf(before), 0, child); }
const r = Reconciler({
  now: Date.now, supportsMutation: true, supportsPersistence: false, supportsHydration: false,
  getRootHostContext: () => ({}), getChildHostContext: (ctx: any) => ctx,
  getPublicInstance: (x: Node) => x, prepareForCommit: () => null, resetAfterCommit: publish,
  createInstance: (type: string, props: any) => ({ id: ++id, type, props, children: [] }),
  createTextInstance: (text: string) => ({ id: ++id, type: 'text', props: {text}, children: [] }),
  appendInitialChild: append, appendChild: append, appendChildToContainer: append,
  removeChild: remove, removeChildFromContainer: remove, insertBefore: insert, insertInContainerBefore: insert,
  finalizeInitialChildren: () => false, shouldSetTextContent: () => false,
  prepareUpdate: () => true, commitUpdate: (n: Node, _: any, _type: string, _old: any, props: any) => { n.props = props; },
  commitTextUpdate: (n: Node, _: string, text: string) => { n.props.text = text; },
  clearContainer: (n: Node) => { n.children = []; },
  scheduleTimeout: g.setTimeout, cancelTimeout: g.clearTimeout, noTimeout: -1,
  supportsMicrotasks: false, isPrimaryRenderer: true, getCurrentEventPriority: () => 1,
  preparePortalMount: () => {}, detachDeletedInstance: () => {},
} as any);
if (process.env.NODE_ENV !== 'production') {
  r.injectIntoDevTools({ bundleType: 1, version: React.version, rendererPackageName: 'hermes-gpui' });
}
const container = r.createContainer(root, 0, null, false, null, '', console.error, null);
g.__click = (id: number) => { r.flushSync(() => callbacks.get(id)?.()); g.__flush(); };
export const View = ({children}: React.PropsWithChildren) => React.createElement('view', null, children);
export const Text = ({children}: React.PropsWithChildren) => React.createElement('text', {text: String(children)});
export const Button = ({children, onClick}: React.PropsWithChildren<{onClick: () => void}>) => React.createElement('button', {text: String(children), onClick});
export function render(element: React.ReactElement) {
  if (g.__updating) { g.__pendingElement = element; return; }
  r.flushSync(() => r.updateContainer(element, container, null, null));
  g.__flush();
}
