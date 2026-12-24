export interface ChainOptions {
  labels?: Record<string, string>;
  parties?: { name: string; weight: number }[];
  data?: null | { total: string; amounts: string[]; kept: string[] };
}
export function play(node: Element, options: ChainOptions): () => void;
