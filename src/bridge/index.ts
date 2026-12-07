/** Call a registered Rust handler. Payloads and results must be JSON-compatible. */
export function callNative<Args, Result>(name: string, payload: Args): Result {
  return native.call(name, payload) as Result;
}

/** Define a typed entry point once, then call it like a regular function. */
export function nativeFunction<Args, Result>(name: string): (payload: Args) => Result {
  return (payload) => callNative<Args, Result>(name, payload);
}
