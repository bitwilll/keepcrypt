// What a build fixes. build.mjs replaces this module's values with the build's own (config.release.json by
// default). The values here answer nothing: no key, no registration.
export interface Config {
  readonly host: string | null;
  /** The path the registry is under, "" or such as "/keepcryptdb": before every path of the page and the API. */
  readonly base: string;
  /** "proof": ask for one bucket by its 20-bit prefix. "snapshot": download and verify the whole snapshot. */
  readonly checks: 'proof' | 'snapshot';
  /** Where registrations go: null, nowhere; "", here; or another https origin. */
  readonly register: string | null;
  readonly key: string | null;
  readonly marker: string | null;
  readonly workerUrl: string;
  readonly workerIntegrity: string;
}

export const CONFIG: Config = {
  host: null,
  base: '',
  checks: 'snapshot',
  register: null,
  key: null,
  marker: null,
  workerUrl: '',
  workerIntegrity: '',
};
