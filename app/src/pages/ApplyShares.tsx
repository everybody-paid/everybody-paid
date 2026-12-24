/** The companies directly below: each one's waiting application is included or left out with a reason. */
import type { Application } from '../api/types';
import type { Lot } from '../chain/types';
import { t } from '../i18n';
import { money } from '../i18n/format';
import { Name } from '../ui/parts';

export interface Below { lot: Lot; name: string; application?: Application }

export function ApplyShares({ below, out, setOut }: {
  below: Below[];
  /** Lots left out, with the reason written. */
  out: Record<number, string>;
  setOut: (next: Record<number, string>) => void;
}) {
  return (
    <ul className="rows">
      {below.map(({ lot, name, application }) => {
        const excluded = out[lot.id] !== undefined;
        const toggle = () => {
          const { [lot.id]: _, ...rest } = out;
          setOut(excluded ? rest : { ...rest, [lot.id]: '' });
        };
        return (
          <li key={lot.id} className="share">
            <label className="line">
              {application && <input type="checkbox" checked={!excluded} onChange={toggle} />}
              <span className="grow">
                <b><Name>{name}</Name></b>
                <small><Name>{lot.terms.label}</Name>{!application && ` · ${t('apply.notApplied')}`}</small>
              </span>
              {application && <span className="end num">{money(BigInt(application.gross))}</span>}
            </label>
            {excluded && (
              <label className="field">
                <span>{t('apply.whyOut')}</span>
                <input dir="auto" maxLength={300} value={out[lot.id]} onChange={(e) => setOut({ ...out, [lot.id]: e.target.value })} />
              </label>
            )}
          </li>
        );
      })}
    </ul>
  );
}
