import '@astryxdesign/core/reset.css';
import '@astryxdesign/core/astryx.css';
import './app.css';
import './pages.css';
import './cascade.css';
import './front.css';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { hasConfig, loadConfig } from './chain/config';
import { preferredLanguage, setLanguage, t } from './i18n';
import { SessionProvider } from './state/session';

// A passkey belongs to a name, and browsers refuse an IP address. Both names reach the same machine.
if (location.hostname === '127.0.0.1') location.replace(location.href.replace('127.0.0.1', 'localhost'));

const root = createRoot(document.getElementById('root')!);

async function start() {
  await setLanguage(preferredLanguage()).catch(() => undefined);
  // The last known configuration opens the app without a connection; a fresh one replaces it when it arrives.
  const fresh = loadConfig();
  if (!hasConfig()) await fresh;
  else void fresh.catch(() => undefined);
  root.render(
    <SessionProvider>
      <App />
    </SessionProvider>,
  );
}

start().catch(() => {
  root.render(
    <p className="banner" role="alert">
      {t('err.network')} <button type="button" onClick={() => location.reload()}>{t('retry')}</button>
    </p>,
  );
});

if ('serviceWorker' in navigator && import.meta.env.PROD) void navigator.serviceWorker.register('/sw.js');
