/** A person who signs in on a new device makes a passkey here; a signer approves it once. */
import { Button } from '@astryxdesign/core/Button';
import { TextInput } from '@astryxdesign/core/TextInput';
import { useState } from 'react';
import { me as api } from '../api';
import { sentenceOf } from '../api/http';
import { t } from '../i18n';
import { go } from '../state/router';
import { useSession } from '../state/session';
import { Icon } from '../ui/Icon';
import { deviceName } from './CompanyNew';

export function DevicePage() {
  const { me, signOut } = useSession();
  return (
    <div className="narrow">
      <h1 tabIndex={-1}>{t('device.title')}</h1>
      <Button label={t('auth.passkey')} icon={<Icon name="key" />} variant="primary" size="lg" onClick={() => go('/sign-in')} />
      <ThisDevice />
      <p className="muted"><bdi>{me!.user.email}</bdi></p>
      <Button label={t('me.signOut')} variant="ghost" onClick={() => void signOut()} />
    </div>
  );
}

export function ThisDevice() {
  const { me, company, refresh } = useSession();
  const [label, setLabel] = useState(deviceName);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const companyId = company?.id ?? me?.passkeys.find((p) => p.companyId)?.companyId;
  if (!companyId) return null;
  const waiting = me!.passkeys.some((p) => p.companyId === companyId && p.state === 'waiting');

  const add = async () => {
    setBusy(true);
    setError('');
    try {
      const { createPasskey } = await import('../chain/passkey');
      const made = await createPasskey(me!.user.name || me!.user.email, label);
      await api.addPasskey({ ...made, label, companyId });
      await refresh();
    } catch (e) {
      setError(sentenceOf(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="card stack">
      <h3>{t('device.title')}</h3>
      {waiting && <p className="notice" role="status">{t('device.waiting')}</p>}
      <p className="muted">{t('device.text')}</p>
      <TextInput label={t('device.label')} size="lg" value={label} onChange={setLabel} />
      <Button label={t('device.add')} icon={<Icon name="key" />} size="lg" isLoading={busy} onClick={() => void add()} />
      {error && <p className="notice bad" role="alert">{error}</p>}
    </div>
  );
}
