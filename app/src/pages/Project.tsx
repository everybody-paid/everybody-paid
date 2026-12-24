/** One project: the chain of companies with its money, what happens next, and who can be brought in. */
import { Button } from '@astryxdesign/core/Button';
import type { LotDraft } from '../api/types';
import { calendar } from '../chain/rules';
import { LotStatus, type Snapshot } from '../chain/types';
import { t } from '../i18n';
import { date, money } from '../i18n/format';
import { useNow } from '../state/load';
import { go, Link } from '../state/router';
import { Chain } from '../ui/Chain';
import { Icon } from '../ui/Icon';
import { Gate, Head, Name, RowLink, Section } from '../ui/parts';
import { Changes } from './Changes';
import { ProjectSetup } from './ProjectSetup';
import { useChainPay, useProject, type ProjectView } from './useProject';
import { Applications } from './Applications';

export function Upcoming({ s }: { s: Snapshot }) {
  const now = useNow();
  const items = calendar(s, now);
  if (items.length === 0) return <p className="muted">{t('chain.nothingNext')}</p>;
  return (
    <ol className="timeline">
      {items.map((item, i) => (
        <li key={i}>
          <time dateTime={new Date(item.at * 1000).toISOString()}>{date(item.at)}</time>
          <div>
            <b><Name>{s.lots.find((l) => l.id === item.lot)?.terms.label}</Name></b>
            <span>{t(`next.${item.code}`, { amount: money(item.amount) })}</span>
          </div>
        </li>
      ))}
    </ol>
  );
}

function Drafts({ view, drafts }: { view: ProjectView; drafts: LotDraft[] }) {
  const id = view.project.data!.id;
  const companyName = (companyId: string | undefined) => view.project.data!.parties.find((p) => p.companyId === companyId)?.name;
  return (
    <ul className="rows">
      {drafts.map((d) => (
        <RowLink key={d.id} to={`/projects/${id}/offer/${d.id}`} icon="file"
          title={<Name>{companyName(d.payeeCompanyId) ?? d.label}</Name>} sub={<><Name>{d.label}</Name> · {t('chain.draft')}</>} />
      ))}
    </ul>
  );
}

export function ProjectPage({ id }: { id: string }) {
  const view = useProject(id);
  const chainPay = useChainPay(id, view.project.data?.site ?? undefined);
  return (
    <Gate load={view.project}>
      {(project) => {
        const open = !!project.site;
        const drafts = project.drafts ?? [];
        const s = view.chain.data;
        const subOf = s?.lots.find((l) => l.terms.payee === view.account && l.status !== LotStatus.Offered && l.depth < 3);
        return (
          <>
            <Head title={project.name} back="/projects" backLabel={t('nav.projects')} sub={project.siteAddress && <bdi>{project.siteAddress}</bdi>}>
              {open && view.isClient && <Button label={t('chain.addMain')} icon={<Icon name="plus" />} variant="primary" onClick={() => go(`/projects/${id}/offer`)} />}
              {open && subOf && <Button label={t('chain.addSub')} icon={<Icon name="plus" />} onClick={() => go(`/projects/${id}/offer?parent=${subOf.id}`)} />}
              {open && <Button label={t('chain.record')} icon={<Icon name="file" />} onClick={() => go(`/projects/${id}/record`)} />}
            </Head>
            {!open ? (
              <ProjectSetup project={project} mine={view.isClient} reload={view.reload} />
            ) : (
              <Gate load={view.chain}>
                {(snapshot) => (
                  <>
                    <Changes s={snapshot} view={view} />
                    <div className="board">
                      <Chain snapshot={snapshot} names={view.names} href={(lot) => `/projects/${id}/lots/${lot}`}
                        extra={<small className="testnote">{t('testnet')}</small>} />
                      <div className="side">
                        {chainPay.on && <Applications view={view} s={snapshot} apps={chainPay.applications.data ?? []} />}
                        {drafts.length > 0 && <Section title={t('chain.draft')}><Drafts view={view} drafts={drafts} /></Section>}
                        <Section title={t('chain.calendar')}><Upcoming s={snapshot} /></Section>
                        <p className="muted small">{t('chain.warnDirect')} <Link to="/terms">{t('nav.terms')}</Link></p>
                      </div>
                    </div>
                  </>
                )}
              </Gate>
            )}
          </>
        );
      }}
    </Gate>
  );
}
