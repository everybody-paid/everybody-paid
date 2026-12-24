/** Company data, then one touch that makes the passkey and the company account. Each step is stored as it
 *  happens, so a closed browser continues where it was. */
import { Button } from '@astryxdesign/core/Button';
import { type FormEvent, useState } from 'react';
import { auth, companies, me as meApi } from '../api';
import { Problem, sentenceOf } from '../api/http';
import type { CompanyFields } from '../api/types';
import { t } from '../i18n';
import { go } from '../state/router';
import { useSession } from '../state/session';
import { Icon } from '../ui/Icon';
import { Waiting } from '../ui/parts';
import { assertPasskey } from '../ui/webauthn';
import { CompanyFieldset, emptyCompany } from './CompanyFields';

const PENDING = 'holdback.newAccount';

export function CompanyNew() {
  const { me, company, refresh, choose } = useSession();
  const [fields, setFields] = useState<CompanyFields>(emptyCompany);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  // A company without an account is one whose second step did not finish.
  const half = company && !company.account && company.role === 'admin' && !location.search.includes('another') ? company : undefined;

  const makeAccount = async (companyId: string) => {
    const stored = JSON.parse(localStorage.getItem(PENDING) ?? 'null') as null | { companyId: string; account: string; credentialId: string; publicKey: string; tx: string };
    let made = stored?.companyId === companyId ? stored : undefined;
    if (!made) {
      const { createCompanyAccount } = await import('../chain/account');
      made = { companyId, ...(await createCompanyAccount(me!.user.name || me!.user.email)) };
      localStorage.setItem(PENDING, JSON.stringify(made));
    }
    const exists = (e: unknown) => { if (!(e instanceof Problem && e.code === 'exists')) throw e; };
    await meApi.addPasskey({ credentialId: made.credentialId, publicKey: made.publicKey, label: deviceName(), companyId }).catch(exists);
    const { account, credentialId, publicKey, tx } = made;
    // Once a person has a passkey, the service lets a mail-code session do nothing more: sign in with it.
    const { challengeId, challenge } = await auth.options();
    await auth.passkey({ challengeId, ...(await assertPasskey(challenge, credentialId)) });
    await companies.setAccount(companyId, { account, credentialId, publicKey, tx }).catch(exists);
    localStorage.removeItem(PENDING);
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError('');
    try {
      let id = half?.id;
      if (!id) {
        const needed = { 'co.name': fields.name, 'co.street': fields.street, 'co.postcode': fields.postcode, 'co.city': fields.city, 'co.country': fields.country } as const;
        const missing = Object.entries(needed).filter(([, value]) => !value.trim()).map(([key]) => t(key as 'co.name'));
        if (missing.length) return setError(`${t('err.required')} (${missing.join(', ')})`);
        id = (await companies.create(fields)).id;
        choose(id);
        await refresh();
      }
      await makeAccount(id);
      await refresh();
      go(sessionStorage.getItem('holdback.return') ?? '/', true);
      sessionStorage.removeItem('holdback.return');
    } catch (e) {
      setError(sentenceOf(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="narrow">
      <h1 tabIndex={-1}>{t('co.new')}</h1>
      <form className="card stack" onSubmit={submit} noValidate>
        {half ? <p><b dir="auto">{half.name}</b><br /><span className="muted">{t('co.finish')}</span></p> : <CompanyFieldset value={fields} onChange={setFields} />}
        <p className="money-note"><Icon name="key" size={16} /> {t('co.accountHint')}</p>
        {busy && <Waiting text={t('co.making')} />}
        {error && <p className="notice bad" role="alert">{error}</p>}
        <Button type="submit" label={t('co.account')} icon={<Icon name="key" />} variant="primary" size="lg" isLoading={busy} />
      </form>
    </div>
  );
}

export function deviceName(): string {
  const agent = navigator.userAgent;
  const device = /iPhone/.test(agent) ? 'iPhone' : /iPad/.test(agent) ? 'iPad' : /Android/.test(agent) ? 'Android' : /Mac/.test(agent) ? 'Mac' : /Windows/.test(agent) ? 'Windows' : 'Linux';
  const browser = /Edg\//.test(agent) ? 'Edge' : /Firefox\//.test(agent) ? 'Firefox' : /Chrome\//.test(agent) ? 'Chrome' : 'Safari';
  return `${device} · ${browser}`;
}

