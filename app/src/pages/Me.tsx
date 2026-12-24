/** A person's own things: name, devices, sessions, mail, calendar, export and deletion, language. */
import { Button } from '@astryxdesign/core/Button';
import { Switch } from '@astryxdesign/core/Switch';
import { TextInput } from '@astryxdesign/core/TextInput';
import { useState } from 'react';
import { me as api } from '../api';
import { sentenceOf } from '../api/http';
import { known, type Language, LANGUAGES, setLanguage, currentLanguage, t } from '../i18n';
import { dateTime } from '../i18n/format';
import { useLoad } from '../state/load';
import { useSession } from '../state/session';
import { Icon } from '../ui/Icon';
import { Gate, Head, Name, Section, Select } from '../ui/parts';
import { CopyLink } from './Invite';
import { ThisDevice } from './ThisDevice';

function Mails() {
  const load = useLoad('notifications', api.notifications);
  const [error, setError] = useState('');
  const set = (next: { reminders: boolean; activity: boolean }) =>
    void api.setNotifications(next).then(load.reload, (e) => setError(sentenceOf(e)));
  return (
    <Section title={t('me.mails')}>
      <Gate load={load}>
        {(n) => (
          <div className="card stack">
            <Switch label={t('me.reminders')} value={n.reminders} onChange={(reminders) => set({ ...n, reminders })} />
            <Switch label={t('me.activity')} value={n.activity} onChange={(activity) => set({ ...n, activity })} />
            {error && <p className="notice bad" role="alert">{error}</p>}
          </div>
        )}
      </Gate>
    </Section>
  );
}

export function MePage() {
  const { me, refresh, signOut } = useSession();
  const [name, setName] = useState(me!.user.name);
  const [feed, setFeed] = useState('');
  const [error, setError] = useState('');
  const run = (work: () => Promise<unknown>) => {
    setError('');
    void work().then(() => refresh(), (e) => setError(sentenceOf(e)));
  };

  return (
    <>
      <Head title={t('me.title')} sub={<bdi>{me!.user.email}</bdi>}>
        <Button label={t('me.signOut')} variant="ghost" onClick={() => void signOut()} />
      </Head>
      {error && <p className="notice bad" role="alert">{error}</p>}
      <div className="card stack">
        <div className="inline">
          <TextInput label={t('me.name')} size="lg" value={name} onChange={(v) => setName(v.slice(0, 200))} />
          <Button label={t('save')} size="lg" isDisabled={!name.trim() || name === me!.user.name} onClick={() => run(() => api.rename(name.trim()))} />
        </div>
        <Select label={t('nav.language')} options={Object.entries(LANGUAGES)} value={currentLanguage()} onChange={(e) => void setLanguage(e.target.value as Language)} />
      </div>
      <Section title={t('me.passkeys')}>
        <ul className="rows">
          {me!.passkeys.map((p) => {
            const state = known(`me.state.${p.state}`);
            return (
              <li key={p.id} className="row wrap">
                <span className="badge"><Icon name="key" /></span>
                <span className="grow">
                  <b><Name>{p.label}</Name></b>
                  <small><Name>{me!.companies.find((c) => c.id === p.companyId)?.name}</Name> · {state ? t(state) : p.state}{p.lastUsed ? ` · ${t('me.lastUsed', { date: dateTime(p.lastUsed) })}` : ''}</small>
                </span>
                <Button label={t('remove')} variant="ghost" onClick={() => { if (confirm(`${t('remove')}: ${p.label}?`)) run(() => api.removePasskey(p.id)); }} />
              </li>
            );
          })}
        </ul>
        <ThisDevice />
      </Section>
      <Section title={t('me.sessions')}>
        <ul className="rows">
          {me!.sessions.map((s) => (
            <li key={s.id} className="row wrap">
              <span className="grow"><b><Name>{s.device}</Name></b><small>{dateTime(s.lastSeen)}{s.current && ` · ${t('me.thisSession')}`}</small></span>
              {!s.current && <Button label={t('me.end')} variant="ghost" onClick={() => run(() => api.endSession(s.id))} />}
            </li>
          ))}
        </ul>
      </Section>
      <Mails />
      <Section title={t('me.calendar')}>
        <div className="card stack">
          <p className="muted">{t('me.calendarHint')}</p>
          <Button label={t('me.calendarMake')} icon={<Icon name="clock" />} onClick={() => run(async () => setFeed((await api.calendar()).url))} />
          {feed && <CopyLink url={new URL(feed, location.origin).href} />}
        </div>
      </Section>
      <div className="actions">
        <Button label={t('me.export')} icon={<Icon name="download" />} href="/v1/me/export" />
        <Button label={t('me.delete')} variant="destructive" onClick={() => {
          if (confirm(`${t('me.delete')}?\n${t('me.deleteText')}`)) {
            void api.remove().then(signOut, (e) => setError(sentenceOf(e)));
          }
        }} />
      </div>
      <p className="muted small">{t('me.deleteText')}</p>
    </>
  );
}
