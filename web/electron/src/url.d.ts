export {};

declare global {
  var pantheonUrl: {
    normalizeUrl: (raw: string) => string;
    isPlainHttpRemote: (raw: string) => boolean;
  };
}
