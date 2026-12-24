/** An invitation, opened by its link: who asks, for what, and only the invited address may accept. */
import { Button } from '@astryxdesign/core/Button';
import { useState } from 'react';
import { invitations } from '../api';
import { sentenceOf } from '../api/http';
import { known, t } from '../i18n';
import { date } from '../i18n/format';
import { useLoad } from '../state/load';
import { go } from '../state/router';
import { useSession } from '../state/session';
import { Gate, Name, Select, Terms } from '../ui/parts';
import { SignIn } from './SignIn';

const roleName = (role: string) => {
  const key = known(`role.${role}`) ?? known(`co.role.${role}`);
  return key ? t(key) : role;
};

export function Join({ token }: { token: string }) {
  const load = useLoad(`join.${token}`, () => invitations.get(token));
  const { me, company, choose, refresh, signOut } = useSession();
  const [chosen, setChosen] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [declined, setDeclined] = useState(false);

  const work = async (job: () => Promise<unknown>) => {
    setBusy(true);
    setError('');
    try {
      await job();
    } catch (e) {
      setError(sentenceOf(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="narrow">
      <h1 tabIndex={-1}>{t('join.title')}</h1>
      <Gate load={load}>
        {(invitation) => {
          const closed = invitation.state === 'open' ? undefined : known(`join.${invitation.state}`) ?? 'join.used';
          const forMember = invitation.kind === 'member';
          const own = me?.companies.filter((c) => c.account) ?? [];
          const target = chosen || (company?.account ? company.id : own[0]?.id);
          return (
            <>
              <div className="card stack">
                <p className="lead"><Name>{t('join.from', { company: invitation.from, role: roleName(invitation.role) })}</Name></p>
                <Terms rows={[
                  ...(invitation.project ? [[t('pj.what'), <Name key="p">{invitation.project}</Name>] as [string, React.ReactNode]] : []),
                  [t('auth.email'), <bdi key="e">{invitation.emailHint}</bdi>],
                  [t('lot.lastDay'), date(invitation.expiresAt)],
                ]} />
              </div>
              {closed ? <p className="notice">{t(closed)}</p> : declined ? <p className="notice">{t('join.declined')}</p> : !me ? (
                <>
                  <p className="muted">{t('join.signIn')}</p>
                  <SignIn invitation={token} onDone={() => undefined} />
                </>
              ) : (
                <div className="stack">
                  <p className="muted"><bdi>{me.user.email}</bdi></p>
                  <Button label={t('join.otherAccount')} variant="ghost" onClick={() => void signOut().then(() => go(`/join/${token}`, true))} />
                  {!forMember && own.length === 0 && (
                    <Button label={t('join.needCompany')} variant="primary" size="lg" onClick={() => (sessionStorage.setItem('holdback.return', location.pathname), go('/company/new'))} />
                  )}
                  {!forMember && own.length > 1 && <Select label={t('join.pick')} options={own.map((c) => [c.id, c.name])} value={target} onChange={(e) => setChosen(e.target.value)} />}
                  {error && <p className="notice bad" role="alert">{error}</p>}
                  <div className="actions">
                    {(forMember || own.length > 0) && (
                      <Button label={t('join.accept')} variant="primary" size="lg" isLoading={busy} onClick={() => void work(async () => {
                        await invitations.accept(token, forMember ? undefined : target);
                        if (!forMember && target) choose(target);
                        await refresh();
                        go('/', true);
                      })} />
                    )}
                    <Button label={t('join.decline')} variant="ghost" size="lg" isDisabled={busy} onClick={() => void work(async () => {
                      await invitations.decline(token);
                      setDeclined(true);
                    })} />
                  </div>
                </div>
              )}
            </>
          );
        }}
      </Gate>
    </div>
  );
}
