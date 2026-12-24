/** The company: test money, people and their roles, the passkeys that can sign, its data. */
import { Button } from '@astryxdesign/core/Button';
import { TextInput } from '@astryxdesign/core/TextInput';
import { type FormEvent, useState } from 'react';
import { companies } from '../api';
import { sentenceOf } from '../api/http';
import type { Company, CompanyRole } from '../api/types';
import { t } from '../i18n';
import { money } from '../i18n/format';
import { useLoad } from '../state/load';
import { go } from '../state/router';
import { type Company as Mine, useSession } from '../state/session';
import { Icon } from '../ui/Icon';
import { Gate, Head, Name, Section, Select, Waiting } from '../ui/parts';
import { CompanyFieldset } from './CompanyFields';
import { CopyLink } from './Invite';
import { Keys } from './Keys';

const ROLES: CompanyRole[] = ['admin', 'signer', 'preparer', 'viewer'];
const roleOptions = () => ROLES.map((r): [string, string] => [r, t(`co.role.${r}`)]);

function Money({ mine }: { mine: Mine }) {
  const load = useLoad(`balance.${mine.account}`, async () => {
    const { balanceOf, tokenAddress } = await import('../chain/chain');
    return balanceOf(tokenAddress(), mine.account!);
  }, 15_000);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState('');
  return (
    <div className="card stack">
      <div>
        <p className="muted small">{t('co.balance')} · {t('testnet')}</p>
        <p className="big">{load.data === undefined ? '…' : money(load.data)}</p>
      </div>
      {mine.role !== 'viewer' && mine.signer && (
        <Button label={t('co.getMoney')} size="lg" isLoading={busy} onClick={() => {
          setBusy(true);
          setNote('');
          void companies.testMoney(mine.id).then(() => (setNote(t('co.gotMoney')), load.reload()), (e) => setNote(sentenceOf(e))).finally(() => setBusy(false));
        }} />
      )}
      {note && <p role="status" className="muted">{note}</p>}
    </div>
  );
}

function People({ company, mine, reload }: { company: Company; mine: Mine; reload: () => void }) {
  const { me, refresh } = useSession();
  const [email, setEmail] = useState('');
  const [role, setRole] = useState<CompanyRole>('signer');
  const [url, setUrl] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const admin = mine.role === 'admin';

  const run = async (work: () => Promise<unknown>) => {
    setBusy(true);
    setError('');
    try {
      await work();
      reload();
    } catch (e) {
      setError(sentenceOf(e));
    } finally {
      setBusy(false);
    }
  };

  const invite = (event: FormEvent) => {
    event.preventDefault();
    if (!/^\S+@\S+\.\S+$/.test(email.trim())) return setError(t('err.email'));
    void run(async () => {
      setUrl((await companies.invite(company.id, email.trim(), role)).url ?? '');
      setEmail('');
    });
  };

  return (
    <Section title={t('co.members')}>
      <ul className="rows">
        {company.members.map((m) => (
          <li key={m.userId} className="row wrap">
            <span className="grow">
              <b><Name>{m.name || m.email}</Name></b>
              <small><bdi>{m.email}</bdi></small>
            </span>
            {admin && m.userId !== me?.user.id ? (
              <>
                <Select label={t('co.role')} options={roleOptions()} value={m.role} onChange={(e) => void run(() => companies.setRole(company.id, m.userId, e.target.value as CompanyRole))} />
                <Button label={t('remove')} variant="ghost" onClick={() => {
                  if (confirm(`${t('co.removeMember', { name: m.name || m.email })}\n${t('co.removeMemberText')}`)) void run(() => companies.removeMember(company.id, m.userId));
                }} />
              </>
            ) : (
              <span className="tag">{t(`co.role.${m.role}`)}</span>
            )}
            {m.userId === me?.user.id && (
              <Button label={t('co.leave')} variant="ghost" onClick={() => {
                if (confirm(t('co.leave'))) void run(async () => (await companies.removeMember(company.id, m.userId), await refresh(), go('/', true)));
              }} />
            )}
          </li>
        ))}
      </ul>
      {admin && (
        <form className="card stack" onSubmit={invite} noValidate>
          <h3>{t('co.invite')}</h3>
          <TextInput label={t('offer.email')} type="email" size="lg" value={email} onChange={setEmail} />
          <Select label={t('co.role')} options={roleOptions()} value={role} onChange={(e) => setRole(e.target.value as CompanyRole)} />
          <p className="muted small">{t(`co.roleHint.${role}`)}</p>
          <Button type="submit" label={t('offer.invite')} size="lg" isLoading={busy} />
          {url && <CopyLink url={url} />}
        </form>
      )}
      {busy && <Waiting text={t('loading')} />}
      {error && <p className="notice bad" role="alert">{error}</p>}
    </Section>
  );
}

function Data({ company, mine, reload }: { company: Company; mine: Mine; reload: () => void }) {
  const [fields, setFields] = useState(company);
  const [note, setNote] = useState('');
  const save = (event: FormEvent) => {
    event.preventDefault();
    const { name, street, postcode, city, country, registrationNumber, register, version } = fields;
    void companies.update(company.id, { name, street, postcode, city, country, registrationNumber, register, version })
      .then(() => (setNote(t('co.saved')), reload()), (e) => setNote(sentenceOf(e)));
  };
  if (mine.role !== 'admin') return null;
  return (
    <details className="card">
      <summary><Name>{company.name}</Name></summary>
      <form className="stack" onSubmit={save} noValidate>
        <CompanyFieldset value={fields} onChange={(next) => setFields({ ...fields, ...next })} />
        <Button type="submit" label={t('save')} size="lg" />
        {note && <p role="status">{note}</p>}
        <Button label={t('co.export')} icon={<Icon name="download" />} variant="ghost" href={`/v1/companies/${company.id}/export.zip`} />
      </form>
    </details>
  );
}

export function CompanyPage({ mine }: { mine: Mine }) {
  const load = useLoad(`company.${mine.id}`, () => companies.get(mine.id), 30_000);
  const { me, choose } = useSession();
  return (
    <>
      <Head title={<bdi>{mine.name}</bdi>} sub={t(`co.role.${mine.role}`)}>
        {(me?.companies.length ?? 0) > 1 && <Select label={t('co.switch')} options={me!.companies.map((c) => [c.id, c.name])} value={mine.id} onChange={(e) => choose(e.target.value)} />}
        <Button label={t('co.new')} variant="ghost" onClick={() => go('/company/new?another')} />
      </Head>
      {mine.account && <Money key={mine.account} mine={mine} />}
      <Gate load={load}>
        {(company) => (
          <>
            {company.account && <Keys key={company.id} company={company} reload={() => void load.reload()} />}
            <People company={company} mine={mine} reload={() => void load.reload()} />
            <Data key={company.version} company={company} mine={mine} reload={() => void load.reload()} />
          </>
        )}
      </Gate>
    </>
  );
}
