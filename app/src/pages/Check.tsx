import { useState } from 'react';
import { chainRoutes } from '../api';
import { sentenceOf } from '../api/http';
import { t } from '../i18n';
import { Icon } from '../ui/Icon';
import { Head, Waiting } from '../ui/parts';

export function Check() {
  const [result, setResult] = useState<{ ok: boolean; lines: string[] }>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  const check = async (file: File | undefined) => {
    if (!file) return;
    setResult(undefined);
    setError('');
    setBusy(true);
    try {
      if (file.size > 4_000_000) throw new Error('large');
      setResult(await chainRoutes.check(JSON.parse(await file.text())));
    } catch (e) {
      setError(e instanceof SyntaxError ? t('check.bad') : sentenceOf(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="narrow">
      <Head title={t('check.title')} sub={t('check.text')} />
      <label className="drop big-drop" onDragOver={(e) => e.preventDefault()} onDrop={(e) => (e.preventDefault(), void check(e.dataTransfer.files[0]))}>
        <Icon name="file" size={30} />
        <span>{t('check.file')}</span>
        <input type="file" accept="application/json,.json" className="sr" onChange={(e) => void check(e.target.files?.[0])} />
      </label>
      <div aria-live="polite" className="stack">
        {busy && <Waiting text={t('rec.checking')} />}
        {error && <p className="notice bad" role="alert">{error}</p>}
        {result && (
          <>
            <p className={result.ok ? 'notice good' : 'notice bad'}><Icon name={result.ok ? 'check' : 'alert'} /> {t(result.ok ? 'check.ok' : 'check.bad')}</p>
            <ul className="lines" dir="ltr">{result.lines.map((line, i) => <li key={i}>{line}</li>)}</ul>
          </>
        )}
      </div>
    </div>
  );
}
