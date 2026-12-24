/** A company's application for payment: its own progress by trade and the shares of the companies below,
 *  what it will receive and what is kept, before one signature. */
import { Button } from '@astryxdesign/core/Button';
import { useState } from 'react';
import { Problem } from '../api/http';
import type { Application } from '../api/types';
import { calls } from '../chain/pay';
import { lotById, split } from '../chain/rules';
import { type Lot, LotStatus, type Snapshot } from '../chain/types';
import { t } from '../i18n';
import { money } from '../i18n/format';
import { useSession } from '../state/session';
import { Gate, Head, Name, Section, Terms } from '../ui/parts';
import { type ActionSpec, SignSheet } from '../ui/SignSheet';
import { nameIn } from './actions';
import { ApplyShares, type Below } from './ApplyShares';
import { asLines, lineAmount, loadWork, saveWork, TradeLines } from './TradeLines';
import { useChainPay, useProject, type ProjectView } from './useProject';

const DAY = 86_400;

function Form({ view, s, lot, apps, projectId, look }: { view: ProjectView; s: Snapshot; lot: Lot; apps: Application[]; projectId: string; look: () => void }) {
  const { signing } = useSession();
  const [work, setWork] = useState(() => loadWork(s.address, lot.id, lot.invoices));
  const [out, setOut] = useState<Record<number, string>>({});
  const [fee, setFee] = useState('');
  const [sheet, setSheet] = useState<ActionSpec>();

  const number = lot.invoices + 1;
  const now = Math.floor(Date.now() / 1000);
  const mine = apps.find((a) => a.lot === lot.id);
  const below: Below[] = s.lots
    .filter((l) => l.parent === lot.id && l.status !== LotStatus.Offered && l.status !== LotStatus.Withdrawn)
    .map((l) => ({ lot: l, name: nameIn(view.names, l.terms.payee), application: apps.find((a) => a.lot === l.id) }));
  const included = below.filter((b) => b.application && out[b.lot.id] === undefined);
  // What a company below signed can arrive while this one reads: then the figures on the sheet are old.
  const waiting = below.map((b) => b.application?.digest ?? '').join();
  const [seen, setSeen] = useState(waiting);
  const [changed, setChanged] = useState(false);
  if (seen !== waiting) {
    setSeen(waiting);
    if (sheet) {
      setSheet(undefined);
      setChanged(true);
    }
  }

  const ownWork = work.reduce((sum, w) => sum + lineAmount(w), 0n);
  const sharesGross = included.reduce((sum, b) => sum + BigInt(b.application!.gross), 0n);
  const gross = ownWork + sharesGross;
  const { holdback } = split(s, lot, gross, now);
  const fromAbove = included.reduce((sum, b) => sum + split(s, b.lot, BigInt(b.application!.gross), now).fromAbove, 0n);
  const cash = gross - sharesGross - holdback + fromAbove;

  const sign = () => {
    const reasons = Object.fromEntries(Object.entries(out).map(([id, why]) => [id, why.trim()]));
    setChanged(false);
    look();
    setSheet({
      key: `${s.address}:${lot.id}:apply${number}`,
      title: t('apply.title'),
      money: t('apply.money'),
      confirm: t('apply.sign'),
      who: signing!,
      details: [[t('apply.youGet'), money(cash)], [t('apply.kept'), money(holdback)]],
      fields: [{ name: 'note', label: t('field.note'), type: 'note' }],
      paper: { projectId, lot: lot.id, kind: 'application', lines: asLines(work), reasons },
      request: (_, doc) => {
        if (gross <= 0n || cash < 0n) throw new Problem('amount', 'amount');
        if (Object.values(reasons).some((r) => !r)) throw new Problem('reason', 'reason');
        const untils = included.map((b) => b.application!.validUntil);
        return calls.apply(s.address, lot.id, {
          gross,
          least: cash,
          earlyFeeBps: Math.round(Math.min(100, Math.max(0, Number(fee.replace(',', '.')) || 0)) * 100),
          validUntil: Math.min(now + 30 * DAY, ...untils),
          shares: included.map((b) => ({ lot: b.lot.id, digest: b.application!.digest })),
          leftOut: Object.keys(out).map(Number),
        }, doc);
      },
      done: () => saveWork(s.address, lot.id, number, work),
    });
  };

  const withdraw = () => setSheet({
    key: `${s.address}:${lot.id}:withdrawApplication${number}`,
    title: t('apply.withdraw'),
    money: t('money.withdraw'),
    confirm: t('sign.button'),
    who: signing!,
    request: () => calls.withdraw(s.address, lot.id),
  });

  return (
    <>
      {mine && (
        <div className="notice">
          <span>{t('apply.waiting', { amount: money(BigInt(mine.gross)), name: nameIn(view.names, lot.payer) })}</span>
          {!mine.locked && <Button label={t('apply.withdraw')} size="sm" onClick={withdraw} />}
          {mine.locked && <small className="muted">{t('apply.locked')}</small>}
        </div>
      )}
      {!mine?.locked && (
        <>
          <Section title={t('apply.yourWork')}><TradeLines work={work} set={setWork} /></Section>
          {below.length > 0 && (
            <Section title={t('apply.below')}><ApplyShares below={below} out={out} setOut={setOut} /></Section>
          )}
          <div className="card sum-up" aria-live="polite">
            <small>{t('apply.youGet')}</small>
            <strong className="num">{money(cash > 0n ? cash : 0n)}</strong>
            <small>{t('testnet')}</small>
          </div>
          <Terms rows={[
            [t('apply.total'), money(gross)],
            ...(sharesGross > 0n ? ([[t('apply.toBelow'), money(sharesGross)]] as [string, string][]) : []),
            [t('apply.kept'), money(holdback)],
            ...(fromAbove > 0n ? ([[t('pay.above'), money(fromAbove)]] as [string, string][]) : []),
          ]} />
          <label className="field">
            <span>{t('apply.early')}</span>
            <input inputMode="decimal" value={fee} placeholder="0" onChange={(e) => setFee(e.target.value)} />
          </label>
          {changed && <p className="notice bad" role="alert">{t('apply.changedBelow')}</p>}
          <Button label={t('apply.sign')} variant="primary" size="lg" isDisabled={!signing || gross <= 0n} onClick={sign} />
          {!signing && <p className="notice">{t('lot.notSigner')}</p>}
        </>
      )}
      {sheet && <SignSheet spec={sheet} onClose={(done) => (setSheet(undefined), look(), done && view.reload())} />}
    </>
  );
}

export function Apply({ id, lotId }: { id: string; lotId: number }) {
  const view = useProject(id);
  const { on, applications } = useChainPay(id, view.project.data?.site ?? undefined);
  return (
    <div className="narrow">
      <Head title={t('apply.title')} back={`/projects/${id}`} backLabel={view.project.data?.name} />
      <Gate load={view.chain}>
        {(s) => {
          const lot = lotById(s, lotId);
          if (!lot || lot.terms.payee !== view.account) return <p className="notice bad" role="alert">{t('err.not_allowed')}</p>;
          if (!on) return <p className="notice">{t('apply.notHere')}</p>;
          return (
            <>
              <p className="muted"><Name>{lot.terms.label}</Name></p>
              <Gate load={applications}>{(apps) => <Form view={view} s={s} lot={lot} apps={apps} projectId={id} look={() => void applications.reload()} />}</Gate>
            </>
          );
        }}
      </Gate>
    </div>
  );
}
