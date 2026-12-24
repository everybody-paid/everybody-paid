import react from '@vitejs/plugin-react';
import process from 'node:process';
import { defineConfig, type Plugin } from 'vite';

// Where `holdback serve` listens. Set HOLDBACK_URL if the port is taken.
const service = process.env.HOLDBACK_URL ?? 'http://127.0.0.1:8787';

// The service worker keeps these, so that every page opens without reception.
const shellList: Plugin = {
  name: 'holdback-shell-list',
  generateBundle(_, bundle) {
    this.emitFile({ type: 'asset', fileName: 'shell.json', source: JSON.stringify(Object.keys(bundle).map((f) => `/${f}`).filter((f) => f !== '/index.html')) });
  },
};

export default defineConfig({
  plugins: [react(), shellList],
  server: {
    port: 8788,
    proxy: { '/v1': service },
  },
  preview: { port: 8788, proxy: { '/v1': service } },
});
