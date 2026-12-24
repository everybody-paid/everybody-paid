import { Button } from '@astryxdesign/core/Button';
import { TextInput } from '@astryxdesign/core/TextInput';
import { type FormEvent, useState } from 'react';
import { auth, me as meApi } from '../api';
import { sentenceOf } from '../api/http';
import { t } from '../i18n';
import { go } from '../state/router';
import { useSession } from '../state/session';
import { Icon } from '../ui/Icon';
import { assertPasskey } from '../ui/webauthn';

const works = () => !!window.PublicKeyCredential;

/** Passkey first; the mail code for the first visit and for a new device. */
export function SignIn({ invitation, onDone }: { invitation?: string; onDone?: () => void }) {
  const { refresh } = useSession();
  const [email, setEmail] = useState('');
  const [code, setCode] = useState('');
  const [name, setName] = useState('');
  const [step, setStep] = useState<'email' | 'code' | 'name'>('email');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  const attempt = async (work: () => Promise<void>) => {
    setBusy(true);
    setError('');
    try {
      await work();
    } catch (e) {
      setError(sentenceOf(e));
    } finally {
      setBusy(false);
    }
  };

  const arrive = async () => {
    const next = await refresh();
    if (!next) return;
    if (onDone) return onDone();
    go(next.companies.length || next.passkeys.length ? '/' : '/company/new', true);
  };

  const byPasskey = () =>
    attempt(async () => {
      const { challengeId, challenge } = await auth.options();
      const proof = await assertPasskey(challenge);
      await auth.passkey({ challengeId, ...proof });
      await arrive();
    });

  const submit = (event: FormEvent) => {
    event.preventDefault();
    void attempt(async () => {
      if (step === 'email') {
        if (!/^\S+@\S+\.\S+$/.test(email.trim())) return setError(t('err.email'));
        await auth.code(email.trim());
        setStep('code');
      } else if (step === 'code') {
        const { isNew } = await auth.verify(email.trim(), code.replace(/\s/g, ''), invitation);
        if (isNew) setStep('name');
        else await arrive();
      } else {
        if (!name.trim()) return setError(t('err.required'));
        await meApi.rename(name.trim());
        await arrive();
      }
    });
  };

  return (
    <div className={onDone ? 'stack' : 'narrow'}>
      {!onDone && <h1 tabIndex={-1}>{t('auth.title')}</h1>}
      {step === 'email' && works() && (
        <>
          <Button label={t('auth.passkey')} icon={<Icon name="key" />} variant="primary" size="lg" isLoading={busy} onClick={() => void byPasskey()} />
          <p className="divider">{t('auth.or')}</p>
        </>
      )}
      {!works() && <p className="notice bad" role="alert">{t('auth.noPasskey')}</p>}
      <form className="card stack" onSubmit={submit} noValidate>
        {step === 'email' && <TextInput label={t('auth.email')} type="email" size="lg" htmlName="email" value={email} onChange={setEmail} />}
        {step === 'code' && (
          <>
            <p className="muted">{t('auth.codeSent', { email })}</p>
            <TextInput label={t('auth.code')} size="lg" htmlName="one-time-code" value={code} onChange={setCode} hasAutoFocus />
          </>
        )}
        {step === 'name' && <TextInput label={t('auth.name')} size="lg" htmlName="name" value={name} onChange={setName} hasAutoFocus />}
        {error && <p className="notice bad" role="alert">{error}</p>}
        <Button type="submit" label={step === 'email' ? t('auth.send') : step === 'code' ? t('auth.verify') : t('continue')} size="lg" variant={step === 'email' ? 'secondary' : 'primary'} isLoading={busy} />
        {step === 'code' && <Button label={t('auth.otherEmail')} variant="ghost" onClick={() => (setStep('email'), setCode(''), setError(''))} />}
      </form>
    </div>
  );
}
