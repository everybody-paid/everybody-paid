/** What was asked for, by whom and why: progress by trade, and every company that is not in this payment. */
import type { Application } from '../api/types';
import { lotById } from '../chain/rules';
import type { Snapshot } from '../chain/types';
import { t } from '../i18n';
import { money, percent } from '../i18n/format';
import { Name, Section, Terms } from '../ui/parts';
import { nameIn } from './actions';

export function ApplicationDetail({ s, top, all, names }: { s: Snapshot; top: Application; all: Application[]; names: Record<string, string> }) {
  const included: Application[] = [];
  const collect = (a: Application) => {
    included.push(a);
    for (const share of a.shares) {
      const below = all.find((x) => x.lot === share.lot && x.digest === share.digest);
      if (below) collect(below);
    }
  };
  collect(top);
  const who = (lot: number) => {
    const found = lotById(s, lot);
    return found ? nameIn(names, found.terms.payee) : String(lot);
  };
  const leftOut = included.flatMap((a) => a.leftOut);
  const later = all.filter((a) => included.some((i) => lotById(s, a.lot)?.parent === i.lot && !i.shares.some((x) => x.lot === a.lot) && !i.leftOut.some((x) => x.lot === a.lot)));

  return (
    <>
      {(leftOut.length > 0 || later.length > 0) && (
        <Section title={t('pay.leftOut')}>
          <ul className="rows">
            {leftOut.map((l) => (
              <li key={l.lot} className="row">
                <span className="grow"><b><Name>{who(l.lot)}</Name></b><small><Name>{l.reason}</Name></small></span>
              </li>
            ))}
            {later.map((a) => (
              <li key={a.lot} className="row">
                <span className="grow"><b><Name>{who(a.lot)}</Name></b><small>{t('pay.cameLater')}</small></span>
                <span className="end num">{money(BigInt(a.gross))}</span>
              </li>
            ))}
          </ul>
        </Section>
      )}
      <Section title={t('pay.asked')}>
        {included.map((a) => (
          <details className="card" key={a.lot}>
            <summary><Name>{who(a.lot)}</Name> · <span className="num">{money(BigInt(a.gross))}</span></summary>
            <div>
              <Terms rows={a.lines.map((line) => [`${line.trade} · ${percent(line.percentDone * 100)}`, money(BigInt(line.amount))])} />
            </div>
          </details>
        ))}
      </Section>
    </>
  );
}
