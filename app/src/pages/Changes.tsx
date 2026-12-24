/** New addresses and changed terms that wait: who may refuse or sign, and until when. */
import { Button } from '@astryxdesign/core/Button';
import { useState } from 'react';
import { type Pending, pending } from '../chain/rules';
import type { Snapshot } from '../chain/types';
import { t } from '../i18n';
import { date } from '../i18n/format';
import { useNow } from '../state/load';
import { useSession } from '../state/session';
import { Name, Section, Select } from '../ui/parts';
import { type ActionSpec, SignSheet } from '../ui/SignSheet';
import { nameIn } from './actions';
import type { ProjectView } from './useProject';

export function Changes({ s, view }: { s: Snapshot; view: ProjectView }) {
  const { signing } = useSession();
  const now = useNow();
  const [sheet, setSheet] = useState<ActionSpec>();
  const me = signing?.account;
  const items = pending(s, me, now);
  const judge = !!me && s.terms.adjudicators.includes(me);
  const [lot, setLot] = useState('');
  const [company, setCompany] = useState('');

  const sign = (item: Pending, action: Pending['can'][number]) => {
    const change = item.proposal.id;
    setSheet({
      key: `${s.address}:change${change}:${action}`,
      title: t(`change.${action}`),
      money: t(`money.${action}`),
      confirm: t('sign.button'),
      who: signing!,
      request: () => ({ contract: s.address, kind: 'site', fn: action, args: action === 'execute' ? { change } : { by: me, change } }),
    });
  };

  const propose = () => {
    const chosen = view.project.data?.parties.find((p) => p.companyId === company);
    if (!chosen?.account || !lot) return;
    setSheet({
      key: `${s.address}:${lot}:proposePayee`,
      title: t('act.proposePayee'),
      money: t('money.proposePayee'),
      confirm: t('sign.button'),
      details: [[t('offer.payee'), nameIn(view.names, s.lots.find((l) => l.id === Number(lot))!.terms.payee)], [t('field.company'), chosen.name]],
      who: signing!,
      paper: { projectId: view.project.data!.id, lot: Number(lot), kind: 'change' },
      request: (_, doc) => ({ contract: s.address, kind: 'site', fn: 'propose', args: { by: me, change: { tag: 'Payee', values: [Number(lot), chosen.account] }, doc } }),
    });
  };

  return (
    <>
      {items.length > 0 && (
        <Section title={t('change.title')}>
          <ul className="rows">
            {items.map((item) => {
              const { tag, values } = item.proposal.change;
              const next = tag === 'Payee' ? String(values[1]) : tag === 'Client' ? String(values[0]) : undefined;
              return (
                <li key={item.proposal.id} className="notice">
                  <span className="grow">
                    <b>{t(`change.${tag}`)}</b> {item.lot && <Name>{item.lot.terms.label}</Name>}
                    <small>{next && <><Name>{nameIn(view.names, next)}</Name> · </>}{t('change.until', { date: date(item.objectUntil && now < item.objectUntil ? item.objectUntil : item.runsOut) })}</small>
                  </span>
                  <span className="actions">
                    {item.can.map((action) => <Button key={action} label={t(`change.${action}`)} variant={action === 'object' ? 'primary' : 'secondary'} onClick={() => sign(item, action)} />)}
                  </span>
                </li>
              );
            })}
          </ul>
        </Section>
      )}
      {judge && s.lots.length > 0 && (
        <details className="card">
          <summary>{t('act.proposePayee')}</summary>
          <div className="stack">
            <Select label={t('offer.label')} value={lot} onChange={(e) => setLot(e.target.value)}
              options={[['', '—'], ...s.lots.map((l): [string, string] => [String(l.id), `${nameIn(view.names, l.terms.payee)} · ${l.terms.label}`])]} />
            <Select label={t('field.company')} value={company} onChange={(e) => setCompany(e.target.value)}
              options={[['', '—'], ...(view.project.data?.parties ?? []).filter((p) => p.account).map((p): [string, string] => [p.companyId, p.name])]} />
            <Button label={t('act.proposePayee')} isDisabled={!lot || !company} onClick={propose} />
          </div>
        </details>
      )}
      {sheet && <SignSheet spec={sheet} onClose={(changed) => (setSheet(undefined), changed && view.reload())} />}
    </>
  );
}
