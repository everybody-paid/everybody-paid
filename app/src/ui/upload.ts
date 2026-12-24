/** Files on their way to the service: photos are made small and lose their place data, uploads are retried. */
import { files } from '../api';
import type { TradeLine } from '../api/types';
import { Problem } from '../api/http';
import { sha256 } from '../i18n/format';

const EDGE = 2000;

export async function prepare(file: File): Promise<{ blob: Blob; name: string }> {
  if (!file.type.startsWith('image/')) return { blob: file, name: file.name };
  const picture = await createImageBitmap(file, { imageOrientation: 'from-image' }).catch(() => undefined);
  if (!picture) return { blob: file, name: file.name };
  const scale = Math.min(1, EDGE / Math.max(picture.width, picture.height));
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(picture.width * scale);
  canvas.height = Math.round(picture.height * scale);
  canvas.getContext('2d')!.drawImage(picture, 0, 0, canvas.width, canvas.height);
  picture.close();
  const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/jpeg', 0.85));
  return blob ? { blob, name: file.name.replace(/\.[^.]*$/, '') + '.jpg' } : { blob: file, name: file.name };
}

async function patiently<T>(work: () => Promise<T>): Promise<T> {
  for (let attempt = 1; ; attempt += 1) {
    try {
      return await work();
    } catch (error) {
      if (attempt >= 3 || !(error instanceof Problem) || error.code !== 'network') throw error;
      await new Promise((done) => setTimeout(done, attempt * 2000));
    }
  }
}

const NONE = new Uint8Array(32);

export interface Paper {
  projectId: string;
  lot: number;
  kind: string;
  /** For an application for payment: progress by trade, and why a company below was left out. */
  lines?: TradeLine[];
  reasons?: Record<string, string>;
}

/** The fingerprint that goes on the chain: of the manifest the service returns, checked here; zeros for nothing. */
export async function bundle(paper: Paper | undefined, note: string, chosen: File[]): Promise<Uint8Array> {
  if (!paper || (!note.trim() && chosen.length === 0 && !paper.lines?.length)) return NONE;
  const fileIds: string[] = [];
  for (const file of chosen) {
    const { blob, name } = await prepare(file);
    fileIds.push((await patiently(() => files.upload(paper.projectId, blob, name))).id);
  }
  const { doc } = await patiently(() => files.bundle({ ...paper, note: note.trim(), fileIds }));
  const { manifest } = await files.get(doc);
  const digest = await sha256(new TextEncoder().encode(manifest));
  if (Array.from(digest, (b) => b.toString(16).padStart(2, '0')).join('') !== doc) throw new Problem('generic', 'manifest mismatch');
  return digest;
}
