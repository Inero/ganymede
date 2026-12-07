/** Native functions installed by the Ganymede Hermes host. */
interface GanymedeNative {
  readonly math: {
    add(a: number, b: number): number;
  };
}
