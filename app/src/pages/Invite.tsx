/** Invite by mail. The link is shown too, for when a mail does not arrive. */
import { Button } from '@astryxdesign/core/Button';
import { TextInput } from '@astryxdesign/core/TextInput';
import { type FormEvent, useState } from 'react';
import { projects } from '../api';
import { sentenceOf } from '../api/http';
import { t } from '../i18n';
import { Icon } from '../ui/Icon';

export function CopyLink({ url }: { url: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="copylink">
      <code dir="ltr">{url}</code>
      <Button label={copied ? t('copied') : t('copy')} size="sm" onClick={() => void navigator.clipboard.writeText(url).then(() => setCopied(true))} />
    </div>
  );
}

export function Invite({ projectId, role, label }: { projectId: string; role: 'adjudicator' | 'certifier' | 'contractor'; label: string }) {
  const [email, setEmail] = useState('');
  const [url, setUrl] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  const send = async (event: FormEvent) => {
    event.preventDefault();
    if (!/^\S+@\S+\.\S+$/.test(email.trim())) return setError(t('err.email'));
    setBusy(true);
    setError('');
    try {
      const made = await projects.invite(projectId, { email: email.trim(), role });
      setUrl(made.url);
      setEmail('');
    } catch (e) {
      setError(sentenceOf(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <form className="stack tight" onSubmit={send} noValidate>
      <div className="inline">
        <TextInput label={t('offer.email')} type="email" size="lg" value={email} onChange={setEmail} startIcon={<Icon name="mail" size={16} />} />
        <Button type="submit" label={label} size="lg" isLoading={busy} />
      </div>
      {error && <p className="notice bad" role="alert">{error}</p>}
      {url && (
        <>
          <p className="success small" role="status"><Icon name="check" size={16} /> {t('pj.waitAccept')}</p>
          <CopyLink url={url} />
        </>
      )}
    </form>
  );
}
