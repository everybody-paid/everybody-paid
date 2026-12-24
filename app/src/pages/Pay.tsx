/** One application and everything it includes: who gets what, what is left out, and one button for the
 *  payer. After the touch the money is shown arriving, once the network has it. */
import { Button } from '@astryxdesign/core/Button';
import { useState } from 'react';
import { call, Problem } from '../api/http';
import type { Application } from '../api/types';
import { txUrl } from '../chain/config';
import { calls, paidChain, quote, type Share } from '../chain/pay';
import { lotById } from '../chain/rules';
import type { Snapshot } from '../chain/types';
import { t } from '../i18n';
import { dateTime, money } from '../i18n/format';
import { useLoad } from '../state/load';
import { chime } from '../state/live';
import { Link } from '../state/router';
import { useSession } from '../state/session';
import { Cascade } from '../ui/Cascade';
import { Icon } from '../ui/Icon';
import { useEntries } from '../ui/Papers';
import { Failure, Gate, Head } from '../ui/parts';
import { type ActionSpec, SignSheet } from '../ui/SignSheet';
import { nameIn } from './actions';
import { ApplicationDetail } from './ApplicationDetail';
import { drops } from './drops';
import { useChainPay, useProject, type ProjectView } from './useProject';

interface Paid { shares: Share[]; total: bigint; number: number; at: number }

/** The entry of this payment, for its public proof. */
async function proofOf(site: string, lot: number, number: number) {
  const entries = await call<{ seq: number; kind: string; lot: number; amounts: string[]; tx?: string }[]>('GET', `/v1/sites/${site}/entries?after=0`);
  return entries.find((e) => e.kind === 'chain_paid' && e.lot === lot && paidChain({ amounts: e.amounts.map(BigInt) }).number === number);
}

function Landed({ view, s, lot, paid }: { view: ProjectView; s: Snapshot; lot: number; paid: Paid }) {
  const entry = useLoad(`proof.${s.address}.${lot}.${paid.number}`, async () => (await proofOf(s.address, lot, paid.number)) ?? null, 4000);
  const arrived = (lotById(s, lot)?.invoices ?? 0) >= paid.number;
  return (
    <Cascade phase={arrived ? 'landed' : 'sending'} total={paid.total} payer={nameIn(view.names, lotById(s, lot)!.payer)}
      drops={drops(s, paid.shares, view.names, view.account, lot)}
      foot={arrived && (
        <>
          <span>{t(paid.shares.length === 1 ? 'pay.oneTransactionOne' : 'pay.oneTransaction', { n: paid.shares.length, when: dateTime(paid.at) })}</span>
          {entry.data && <Link to={`/proof/${s.address}/${entry.data.seq}`}>{t('pay.proof')} <Icon name="next" size={13} /></Link>}
          {entry.data?.tx && <a href={txUrl(entry.data.tx)} target="_blank" rel="noreferrer">{t('sign.proof')} <Icon name="external" size={13} /></a>}
          <span>{t('testnet')}</span>
        </>
      )} />
  );
}

function Waiting({ view, s, app, all, projectId, onPaid }: {
  view: ProjectView; s: Snapshot; app: Application; all: Application[]; projectId: string; onPaid: (paid: Paid) => void;
}) {
  const { signing } = useSession();
  const [sheet, setSheet] = useState<ActionSpec>();
  const lot = lotById(s, app.lot)!;
  const figures = useLoad(`quote.${s.address}.${app.digest}`, () => quote(s.address, app.lot), 15_000);
  const payer = !!view.account && lot.payer === view.account;
  const shares = figures.data;
  // The payer's one transfer: the gross of the top lot, less what already stands above it.
  const total = shares?.[0] ? shares[0].gross - shares[0].from_above : undefined;
  // This application itself, and the shares inside it: whoever pays one of them may also pay it early.
  const early = [app, ...app.shares.map((share) => all.find((a) => a.lot === share.lot))]
    .filter((a): a is Application => !!a && a.earlyFeeBps > 0 && !a.soldTo && lotById(s, a.lot)?.payer === view.account);

  const pay = () => setSheet({
    key: `${s.address}:${app.lot}:payApplication${app.number}`,
    title: t(shares!.length === 1 ? 'pay.chainButtonOne' : 'pay.chainButton', { total: money(total!), n: shares!.length }),
    money: t('pay.chainMoney'),
    confirm: t('pay.sign'),
    who: signing!,
    details: [[t('pay.total'), money(total!)]],
    invoice: { site: s.address, lot: app.lot, number: app.number },
    request: () => calls.pay(s.address, app),
    done: () => {
      setSheet(undefined);
      chime();
      onPaid({ shares: shares!, total: total!, number: app.number, at: Math.floor(Date.now() / 1000) });
      view.reload();
    },
  });

  const sendBack = () => setSheet({
    key: `${s.address}:${app.lot}:return${app.number}`,
    title: t('pay.sendBack'),
    money: t('money.withdraw'),
    confirm: t('sign.button'),
    who: signing!,
    fields: [{ name: 'note', label: t('field.noteReason'), type: 'note' }],
    paper: { projectId, lot: app.lot, kind: 'rejection' },
    request: (v, doc) => {
      if (!v.note?.trim()) throw new Problem('required', 'reason');
      return calls.sendBack(s.address, app.lot, doc);
    },
  });

  const payEarly = (a: Application) => {
    const now = BigInt(a.least) - (BigInt(a.least) * BigInt(a.earlyFeeBps)) / 10_000n;
    const name = nameIn(view.names, lotById(s, a.lot)!.terms.payee);
    setSheet({
      key: `${s.address}:${a.lot}:early${a.number}`,
      title: t('early.title', { name }),
      money: t('early.money'),
      confirm: t('pay.sign'),
      who: signing!,
      details: [[t('early.now'), money(now)], [t('early.fee'), money(BigInt(a.least) - now)]],
      request: () => calls.payEarly(s.address, a, now),
    });
  };

  return (
    <>
      {shares === undefined ? (
        figures.error !== undefined && <Failure error={figures.error} retry={figures.reload} />
      ) : (
        <Cascade phase="ready" total={total} payer={nameIn(view.names, lot.payer)} drops={drops(s, shares, view.names, view.account, app.lot)}
          actions={payer && !app.locked && signing && (
            <div className="pay-actions">
              <Button label={t(shares.length === 1 ? 'pay.chainButtonOne' : 'pay.chainButton', { total: money(total!), n: shares.length })} variant="primary" size="lg" icon={<Icon name="key" />} onClick={pay} />
              <Button label={t('pay.sendBack')} variant="ghost" size="lg" onClick={sendBack} />
            </div>
          )}
          foot={<span>{t('pay.until', { when: dateTime(app.validUntil) })} · {t('testnet')}</span>} />
      )}
      {early.map((a) => (
        <div className="notice" key={a.lot}>
          <span>{t('early.offer', { name: nameIn(view.names, lotById(s, a.lot)!.terms.payee) })}</span>
          <Button label={t('early.button')} size="sm" onClick={() => payEarly(a)} />
        </div>
      ))}
      <ApplicationDetail s={s} top={app} all={all} names={view.names} />
      {sheet && <SignSheet spec={sheet} onClose={(changed) => (setSheet(undefined), changed && view.reload())} />}
    </>
  );
}

/** Nothing waits any more. If it was paid, say so with the figures: a browser closed during the payment
 *  comes back here. */
function LastPaid({ view, s, lot, project }: { view: ProjectView; s: Snapshot; lot: number; project: string }) {
  const entries = useEntries(s.address, lot);
  const last = [...(entries.data ?? [])].reverse().find((e) => e.kind === 'chain_paid');
  if (!last) return <p className="notice">{t('pay.none')} <Link to={`/projects/${project}/record`}>{t('chain.record')}</Link></p>;
  const { total, shares } = paidChain({ amounts: last.amounts.map(BigInt) });
  return (
    <Cascade phase="landed" total={total} payer={nameIn(view.names, lotById(s, lot)!.payer)}
      drops={drops(s, shares, view.names, view.account, lot)}
      foot={(
        <>
          <span>{t(shares.length === 1 ? 'pay.oneTransactionOne' : 'pay.oneTransaction', { n: shares.length, when: dateTime(Number(last.at)) })}</span>
          <Link to={`/proof/${s.address}/${last.seq}`}>{t('pay.proof')} <Icon name="next" size={13} /></Link>
          <span>{t('testnet')}</span>
        </>
      )} />
  );
}

export function Pay({ id, lotId }: { id: string; lotId: number }) {
  const view = useProject(id);
  const { on, applications } = useChainPay(id, view.project.data?.site ?? undefined);
  const [paid, setPaid] = useState<Paid>();
  return (
    <div className="paypage">
      <Head title={t('pay.chainTitle')} back={`/projects/${id}`} backLabel={view.project.data?.name} />
      <Gate load={view.chain}>
        {(s) => {
          if (paid) return <Landed view={view} s={s} lot={lotId} paid={paid} />;
          if (!on) return <p className="notice">{t('apply.notHere')}</p>;
          return (
            <Gate load={applications}>
              {(all) => {
                const app = all.find((a) => a.lot === lotId);
                return app ? <Waiting view={view} s={s} app={app} all={all} projectId={id} onPaid={setPaid} />
                  : <LastPaid view={view} s={s} lot={lotId} project={id} />;
              }}
            </Gate>
          );
        }}
      </Gate>
    </div>
  );
}
