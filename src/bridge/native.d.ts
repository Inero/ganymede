/** Native modules may extend this interface with their own host bindings. */
interface GanymedeNative {
  /** Synchronous call to a registered Rust handler; errors throw. */
  call(name: string, payload?: unknown): unknown;
}

declare const native: GanymedeNative;
