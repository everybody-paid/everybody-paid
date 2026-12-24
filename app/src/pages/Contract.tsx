/** One contract: its money, the step this company can take now, its last day, claims and files. */
import { Button } from '@astryxdesign/core/Button';
import { useEffect, useState } from 'react';
import { call, sentenceOf } from '../api/http';
import { balanceOf, tokenAddress } from '../chain/chain';
import { actions, lastDay, lotById, type Possible, rolesOn, running } from '../chain/rules';
import { CaseKind, CaseStatus, type Lot, type Snapshot } from '../chain/types';
import { known, t } from '../i18n';
import { date, hex, money, percent } from '../i18n/format';
import { useNow, useOnline } from '../state/load';
import { go } from '../state/router';
import { useSession } from '../state/session';
import { Doc, Papers, Payments, useEntries } from '../ui/Papers';
import { Gate, Head, Name, Section, Terms } from '../ui/parts';
import { type ActionSpec, SignSheet } from '../ui/SignSheet';
import { actionLabel, actionSpec, contractTerms, nameIn } from './actions';
import { useChainPay, useProject, type ProjectView } from './useProject';

function Body({ view, s, lot, projectId, payNow }: { view: ProjectView; s: Snapshot; lot: Lot; projectId: string; payNow: boolean }) {
  const { signing } = useSession();
  const online = useOnline();
  const now = useNow();
  const [sheet, setSheet] = useState<ActionSpec>();
  const [balance, setBalance] = useState<bigint>();
  const roles = rolesOn(s, lot, view.account);
  const chainPay = useChainPay(projectId, s.address);
  const entries = useEntries(s.address, lot.id);
  const application = chainPay.applications.data?.find((a) => a.lot === lot.id);
  // An invoice from the side would break the payment from above that lists this contract.
  const possible = (signing ? actions(s, lot, view.account, now) : []).filter((p) => !(p.action === 'pay' && application?.locked));

  useEffect(() => {
    if (view.account) balanceOf(tokenAddress(), view.account).then(setBalance, () => undefined);
  }, [view.account, s]);

  const run = (p: Possible) => {
    if (p.action === 'offerBelow') return go(`/projects/${projectId}/offer?parent=${lot.id}`);
    const paidBefore = (entries.data ?? []).filter((e) => e.kind === 'invoice_paid')
      .map((e) => ({ gross: BigInt(e.amounts[0] ?? 0), at: Number(e.at) }));
    setSheet(actionSpec({ s, lot, who: signing!, projectId, names: view.names, balance, paidBefore }, p));
  };

  useEffect(() => {
    const pay = payNow && possible.find((p) => p.action === 'pay');
    if (pay) run(pay);
  }, [payNow, !!signing]); // eslint-disable-line react-hooks/exhaustive-deps

  const cases = s.cases.filter((c) => c.lot === lot.id);
  const figures: [string, bigint][] = [
    [t('lot.setAside'), lot.held], [t('lot.claimed'), lot.reserved], [t('lot.released'), lot.released],
    ...(lot.due > 0n ? [[t('lot.due'), lot.due] as [string, bigint]] : []),
    ...(lot.from_above > 0n ? [[t('lot.fromAbove'), lot.from_above] as [string, bigint]] : []),
  ];
  const status = known(`lot.status.${lot.status}`);

  return (
    <>
      <Head title={<Name>{nameIn(view.names, lot.terms.payee)}</Name>} back={`/projects/${projectId}`} backLabel={view.project.data?.name}
        sub={<><Name>{lot.terms.label}</Name> · {percent(lot.terms.rate_bps)} · {status && t(status)}{roles.length > 0 && ` · ${roles.map((r) => t(`role.${r}` as 'role.client')).join(', ')}`}</>} />
      <dl className="figures card">
        {figures.map(([label, value], i) => (
          <div key={label} className={i === 0 ? 'strong' : undefined}>
            <dt>{label}</dt>
            <dd>{money(value)}</dd>
          </div>
        ))}
      </dl>

      {chainPay.on && roles.includes('payee') && running(lot, now) && (
        <Button label={t('apply.title')} variant="primary" size="lg" onClick={() => go(`/projects/${projectId}/apply/${lot.id}`)} />
      )}
      {application && (
        <Button label={t('pay.open', { amount: money(BigInt(application.gross)) })} size="lg" onClick={() => go(`/projects/${projectId}/applications/${lot.id}`)} />
      )}

      {lot.status === 0 && roles.includes('payee') && (
        <>
          <Doc doc={hex(lot.terms.deed)} title={t('offer.agreement')} />
          <Objection project={projectId} lot={lot.id} />
        </>
      )}

      <Section title={t('lot.yourStep')}>
        {!signing && roles.length > 0 ? (
          <p className="notice">{t('lot.notSigner')} <Button label={t('device.add')} size="sm" onClick={() => go('/me')} /></p>
        ) : possible.length === 0 ? (
          <p className="muted">{t('lot.nothing')}</p>
        ) : (
          <div className="actions thumbs">
            {possible.map((p, i) => (
              <Button key={`${p.action}${p.caseId ?? ''}`} label={actionLabel(p.action)} size="lg" variant={i === 0 ? 'primary' : 'secondary'} onClick={() => run(p)} />
            ))}
          </div>
        )}
        {!online && <p className="muted small">{t('saveLater')}</p>}
      </Section>

      <Section title={t('lot.lastDay')}>
        <p className="big">{date(lastDay(s, lot))}</p>
        <p className="muted">{t('lot.lastDayHint')}</p>
        <Terms rows={contractTerms({ s, lot, names: view.names }).slice(1)} />
      </Section>

      {cases.length > 0 && (
        <Section title={t('lot.claims')}>
          <ul className="rows">
            {cases.map((c) => (
              <li key={c.id} className="row">
                <span className="grow">
                  <b>{c.kind === CaseKind.Claim ? t('act.claim') : t('entry.rejection_contested')}</b>
                  <small>{caseState(c.status)} · {date(c.opened_at)}</small>
                  <Papers site={s.address} lot={lot.id} caseId={c.id}
                    kinds={c.kind === CaseKind.Claim ? ['claimed', 'answered', 'claim_decided'] : ['rejection_contested', 'completion_decided']} />
                </span>
                {c.kind === CaseKind.Claim && <span className="end num">{money(c.amount)}</span>}
              </li>
            ))}
          </ul>
        </Section>
      )}
      <Payments site={s.address} lot={lot.id} />
      {sheet && <SignSheet spec={sheet} onClose={(changed) => (setSheet(undefined), payNow && go(`/projects/${projectId}/lots/${lot.id}`, true), changed && view.reload())} />}
    </>
  );
}

/** The contractor does not accept yet: he says what should be different, and the payer is written to. */
function Objection({ project, lot }: { project: string; lot: number }) {
  const [note, setNote] = useState('');
  const [said, setSaid] = useState('');
  const [busy, setBusy] = useState(false);
  const send = () => {
    setBusy(true);
    void call('POST', `/v1/projects/${project}/contracts/${lot}/objection`, { note })
      .then(() => (setSaid(t('object.sent')), setNote('')), (e) => setSaid(sentenceOf(e)))
      .finally(() => setBusy(false));
  };
  return (
    <details className="card stack">
      <summary>{t('object.open')}</summary>
      <label className="field">
        <span>{t('object.what')}</span>
        <textarea dir="auto" rows={3} maxLength={500} value={note} onChange={(e) => setNote(e.target.value)} />
      </label>
      <Button label={t('object.send')} isLoading={busy} isDisabled={!note.trim()} onClick={send} />
      {said && <p role="status" className="muted">{said}</p>}
    </details>
  );
}

const caseState = (status: number) =>
  status === CaseStatus.Waiting ? t('kind.answer_claim') : status === CaseStatus.Contested ? t('kind.decide_claim')
    : status === CaseStatus.Settled ? t('done') : status === CaseStatus.Withdrawn ? t('entry.claim_withdrawn') : t('entry.claim_lapsed');

export function Contract({ id, lotId, payNow }: { id: string; lotId: number; payNow: boolean }) {
  const view = useProject(id);
  return (
    <Gate load={view.project}>
      {() => (
        <Gate load={view.chain}>
          {(s) => {
            const lot = lotById(s, lotId);
            return lot ? <Body view={view} s={s} lot={lot} projectId={id} payNow={payNow} /> : <p className="notice bad" role="alert">{t('notFound')}</p>;
          }}
        </Gate>
      )}
    </Gate>
  );
}
