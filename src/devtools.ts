import './platform';
import { initialize, connectWithCustomMessagingProtocol } from 'react-devtools-core';
import Refresh from 'react-refresh/runtime';
const g = globalThis as any;
initialize();
let receive: ((message: { event: string; payload: any }) => void) | undefined;
let disconnect: (() => void) | undefined;
g.__connectDevtools = () => {
  disconnect?.();
  disconnect = connectWithCustomMessagingProtocol({
  onSubscribe: (listener: typeof receive) => { receive = listener; },
  onUnsubscribe: () => { receive = undefined; },
  onMessage: (event: string, payload: any) => g.__sendDevtools(JSON.stringify({ event, payload })),
  });
};
g.__receiveDevtools = (message: { event: string; payload: any }) => receive?.(message);
Refresh.injectIntoGlobalHook(g);
g.__refresh = Refresh;
