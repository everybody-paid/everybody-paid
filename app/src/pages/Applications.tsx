/** On a project: what waits to be paid, and the way to ask for one's own money. */
import { Button } from '@astryxdesign/core/Button';
import type { Application } from '../api/types';
import { lotById, running } from '../chain/rules';
import type { Snapshot } from '../chain/types';
import { t } from '../i18n';
import { money } from '../i18n/format';
import { go } from '../state/router';
import { Name, RowLink, Section } from '../ui/parts';
import { nameIn } from './actions';
import type { ProjectView } from './useProject';

export function Applications({ view, s, apps }: { view: ProjectView; s: Snapshot; apps: Application[] }) {
  const id = view.project.data!.id;
  const now = Math.floor(Date.now() / 1000);
  const mine = s.lots.filter((l) => l.terms.payee === view.account && running(l, now));
  if (apps.length === 0 && mine.length === 0) return null;
  return (
    <Section title={t('pay.applications')}
      action={mine[0] && <Button label={t('apply.title')} variant="primary" onClick={() => go(`/projects/${id}/apply/${mine[0]!.id}`)} />}>
      {apps.length === 0 ? <p className="muted">{t('pay.noneWaiting')}</p> : (
        <ul className="rows">
          {apps.map((a) => {
            const lot = lotById(s, a.lot);
            if (!lot) return null;
            const payer = lot.payer === view.account;
            return (
              <RowLink key={a.lot} to={`/projects/${id}/applications/${a.lot}`} icon={payer && !a.locked ? 'coin' : 'file'}
                title={<Name>{nameIn(view.names, lot.terms.payee)}</Name>}
                sub={a.locked ? t('pay.included') : t('money.on', { name: nameIn(view.names, lot.payer) })}
                end={<span className="num">{money(BigInt(a.gross))}</span>} />
            );
          })}
        </ul>
      )}
    </Section>
  );
}
