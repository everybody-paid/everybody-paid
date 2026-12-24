/** What the server says about the chain. Kept free of the Stellar SDK, so that the first download stays small. */
import { keep, kept } from '../api/http';

export interface Config {
  network: string;
  passphrase: string;
  rpc: string;
  explorer: string;
  factory: string;
  tokens: { address: string; currency: string; name: string; decimals: number }[];
  account_wasm: string;
  webauthn_verifier: string;
  origin?: string;
  rpId?: string;
  secondsPerDay?: number;
  seconds_per_day?: number;
  sampleSite?: string | null;
  limits?: { fileBytes: number; filesPerBundle: number };
}

let config: Config | undefined = kept<Config>('config')?.data;

export async function loadConfig(): Promise<void> {
  const answer = await fetch('/v1/config', { signal: AbortSignal.timeout(6000) });
  if (!answer.ok) throw new Error(`config ${answer.status}`);
  config = (await answer.json()) as Config;
  keep('config', config);
}

export const hasConfig = () => !!config;

export function chainConfig(): Config {
  if (!config) throw new Error('config not loaded');
  return config;
}

export const secondsPerDay = () => config?.secondsPerDay ?? config?.seconds_per_day ?? 86_400;
export const rpId = () => config?.rpId ?? location.hostname;

export const txUrl = (hash: string) => `${config?.explorer ?? ''}/tx/${hash}`;
export const addressUrl = (address: string) => `${config?.explorer ?? ''}/${address.startsWith('C') ? 'contract' : 'account'}/${address}`;
