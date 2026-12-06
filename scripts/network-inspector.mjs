// Native HTTP observations mapped to Chrome's Network domain. Retain a bounded
// history so the mount request remains inspectable when DevTools attaches later.
export class NetworkInspector {
  records = new Map();
  enabled = new WeakSet();
  reset() { this.records.clear(); }
  handle(socket, command) {
    if (typeof command.method !== 'string' || !command.method.startsWith('Network.')) return false;
    const reply = result => socket.send(JSON.stringify({ id: command.id, result }));
    const error = message => socket.send(JSON.stringify({ id: command.id, error: { code: -32000, message } }));
    switch (command.method) {
      case 'Network.enable':
        this.enabled.add(socket); reply({});
        for (const record of this.records.values()) for (const event of record.events) socket.send(JSON.stringify(event));
        break;
      case 'Network.disable': this.enabled.delete(socket); reply({}); break;
      case 'Network.getResponseBody': {
        const record = this.records.get(command.params?.requestId);
        if (record?.body === undefined) error('Response body is unavailable or has been evicted');
        else reply({ body: record.body, base64Encoded: false });
        break;
      }
      case 'Network.setCacheDisabled':
      case 'Network.setBypassServiceWorker': reply({}); break; // No cache or service workers in the native client.
      case 'Network.getCookies': reply({ cookies: [] }); break;
      default: socket.send(JSON.stringify({ id: command.id, error: { code: -32601, message: `${command.method} is not implemented by this native HTTP inspector` } }));
    }
    return true;
  }
  observe(message, sockets) {
    const timestamp = message.timestamp;
    const raw = message.phase === 'request' ? message.request : message.response;
    const requestId = `fetch-${raw.id}`;
    let record = this.records.get(requestId);
    if (message.phase === 'request') {
      record = { events: [] };
      this.records.set(requestId, record);
      while (this.records.size > 50) this.records.delete(this.records.keys().next().value);
    }
    if (!record) return;
    const emit = (method, params) => {
      const event = { method, params };
      record.events.push(event);
      for (const socket of sockets) if (this.enabled.has(socket) && socket.readyState === 1) socket.send(JSON.stringify(event));
    };
    if (message.phase === 'request') {
      emit('Network.requestWillBeSent', {
        requestId, loaderId: 'native', documentURL: raw.url,
        request: { url: raw.url, method: raw.method, headers: raw.headers, initialPriority: 'High', referrerPolicy: 'no-referrer' },
        timestamp, wallTime: timestamp, initiator: { type: 'script' }, type: 'Fetch',
      });
    } else if (raw.error) {
      emit('Network.loadingFailed', { requestId, timestamp, type: 'Fetch', errorText: raw.error, canceled: false });
    } else {
      record.body = raw.body;
      emit('Network.responseReceived', {
        requestId, loaderId: 'native', timestamp, type: 'Fetch', hasExtraInfo: false,
        response: {
          url: raw.url, status: raw.status, statusText: raw.statusText, headers: raw.headers,
          mimeType: (raw.headers['content-type'] || 'text/plain').split(';')[0],
          connectionReused: false, connectionId: 0, encodedDataLength: raw.encodedDataLength,
          securityState: raw.url.startsWith('https:') ? 'secure' : 'insecure',
        },
      });
      emit('Network.loadingFinished', { requestId, timestamp, encodedDataLength: raw.encodedDataLength });
    }
  }
}
