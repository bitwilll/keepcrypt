// What a build pins. build.mjs replaces this module's values with the build's own (config.release.json by
// default, which pins no key: the page then always answers "Cannot check"). The values here are the same.
export interface Config {
  readonly host: string | null;
  readonly key: string | null;
  readonly marker: string | null;
  readonly workerUrl: string;
  readonly workerIntegrity: string;
}

export const CONFIG: Config = { host: null, key: null, marker: null, workerUrl: '', workerIntegrity: '' };
