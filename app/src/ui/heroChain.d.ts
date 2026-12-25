export interface ChainOptions {
  mode?: 'loop' | 'wait' | 'once';
  done?: boolean;
  labels?: Record<string, string>;
  parties?: { name: string; weight: number }[];
  data?: null | { total: string; amounts: string[]; kept: string[]; wallets?: (i: number, share: number) => string };
}
export function play(node: Element, options: ChainOptions): () => void;
