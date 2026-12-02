// The `browser` condition of the pack-cache file-system exports: nothing here, so a bundler for the web never sees a file-system module and the default detection falls through to none.
export const packCache = () => null;
