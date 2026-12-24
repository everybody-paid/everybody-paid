/** A project before it is on the chain: invite who decides disputes, set the periods, open the account. */
import { Button } from '@astryxdesign/core/Button';
import { TextInput } from '@astryxdesign/core/TextInput';
import { useState } from 'react';
import { projects } from '../api';
import { sentenceOf } from '../api/http';
import type { Periods, Project } from '../api/types';
import { chainConfig, secondsPerDay } from '../chain/config';
import { t } from '../i18n';
import { cutBytes, percent, sha256, unhex } from '../i18n/format';
import { useSession } from '../state/session';
import { Name } from '../ui/parts';
import { type ActionSpec, SignSheet } from '../ui/SignSheet';
import { Invite } from './Invite';

const DEFAULTS: Periods = { certify: 14, answer: 14, decide: 14, object: 14 };
const PERIODS = ['certify', 'answer', 'decide', 'object'] as const;

export function ProjectSetup({ project, mine, reload }: { project: Project; mine: boolean; reload: () => void }) {
  const { signing } = useSession();
  const [periods, setPeriods] = useState<Record<string, string>>(() =>
    Object.fromEntries(PERIODS.map((k) => [k, String((project.periods ?? DEFAULTS)[k])])));
  const [minOwn, setMinOwn] = useState(String(project.minOwnPct ?? 20));
  const [sheet, setSheet] = useState<ActionSpec>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const judges = project.parties.filter((p) => p.roles.includes('adjudicator') && p.account);

  const open = async () => {
    if (!signing) return;
    const numbers = PERIODS.map((k) => Number(periods[k]));
    if (numbers.some((n) => !Number.isInteger(n) || n < 1 || n > 90)) return setError(t('pj.daysField'));
    setBusy(true);
    setError('');
    try {
      const chosen = judges.slice(0, 3);
      const saved: Periods = { certify: numbers[0]!, answer: numbers[1]!, decide: numbers[2]!, object: numbers[3]! };
      await projects.update(project.id, { version: project.version, adjudicators: chosen.map((j) => j.companyId), periods: saved, minOwnPct: Number(minOwn) });
      reload();
      const day = secondsPerDay();
      // The salt follows from the project, so a repeated try cannot open a second account.
      const salt = await sha256(new TextEncoder().encode(project.id));
      const title = cutBytes(project.name, 64);
      setSheet({
        key: `${project.id}:open`,
        title: t('pj.openAccount'),
        money: t('pj.openMoney'),
        confirm: t('sign.button'),
        details: [
          [t('pj.what'), title],
          [t('role.adjudicator'), chosen.map((j) => j.name).join(', ')],
          ...PERIODS.map((k): [string, string] => [t(`pj.${k}`), t('pj.days', { n: saved[k] })]),
          [t('pj.minOwn'), percent(Math.round(Number(minOwn) * 100))],
        ],
        who: signing,
        request: () => ({
          contract: chainConfig().factory,
          kind: 'factory',
          fn: 'open',
          args: {
            salt,
            terms: {
              title, client: signing.account, token: chainConfig().tokens[0]!.address,
              deed: project.agreementDoc ? unhex(project.agreementDoc) : new Uint8Array(32),
              adjudicators: chosen.map((j) => j.account!),
              periods: Object.fromEntries(PERIODS.map((k) => [k, BigInt(saved[k] * day)])),
              min_own_bps: Math.round(Number(minOwn) * 100), vault: undefined,
            },
          },
        }),
        after: (sent) => ({ path: `/v1/projects/${project.id}/opened`, body: { site: sent.result, tx: sent.hash } }),
      });
    } catch (e) {
      setError(sentenceOf(e));
    } finally {
      setBusy(false);
    }
  };

  if (!mine) return <p className="notice">{t('pj.draft')}</p>;

  return (
    <div className="stack">
      <section className="card stack">
        <div>
          <p className="muted small">{t('pj.step', { n: 2 })}</p>
          <h2>{t('pj.who')}</h2>
          <p className="muted">{t('pj.adjudicatorHint')}</p>
        </div>
        {judges.length > 0 && <ul className="chips">{judges.map((j) => <li key={j.companyId}><Name>{j.name}</Name></li>)}</ul>}
        {judges.length < 3 && <Invite projectId={project.id} role="adjudicator" label={t('pj.inviteAdjudicator')} />}
      </section>
      <section className="card stack">
        <div>
          <p className="muted small">{t('pj.step', { n: 3 })}</p>
          <h2>{t('pj.rules')}</h2>
          <p className="muted small">{t('pj.daysField')}</p>
        </div>
        <div className="pair">
          {PERIODS.map((k) => (
            <TextInput key={k} label={t(`pj.${k}`)} size="lg" value={periods[k] ?? ''} onChange={(v) => setPeriods({ ...periods, [k]: v })} />
          ))}
        </div>
        <TextInput label={t('pj.minOwn')} size="lg" value={minOwn} onChange={setMinOwn} />
        {judges.length === 0 && <p className="notice">{t('pj.waitAccept')}</p>}
        {error && <p className="notice bad" role="alert">{error}</p>}
        <Button label={t('pj.openAccount')} variant="primary" size="lg" isLoading={busy} isDisabled={judges.length === 0 || !signing} onClick={() => void open()} />
        {!signing && <p className="muted">{t('lot.notSigner')}</p>}
      </section>
      {sheet && <SignSheet spec={sheet} onClose={(changed) => (setSheet(undefined), changed && reload())} />}
    </div>
  );
}
