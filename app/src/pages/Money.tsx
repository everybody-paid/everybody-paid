/** A company's cash, ahead: what has a date because the contract releases it, and what waits for somebody
 *  to pay. An application that is not paid is never called expected money. */
import { projects } from '../api';
import { call } from '../api/http';
import type { Application, Project } from '../api/types';
import { readSnapshot } from '../chain/chain';
import { supportsChainPay } from '../chain/pay';
import { calendar, lotById } from '../chain/rules';
import { t } from '../i18n';
import { date, dateTime, money } from '../i18n/format';
import { useLoad } from '../state/load';
import type { Company } from '../state/session';
import { Empty, Gate, Head, Name, RowLink, Section } from '../ui/parts';
import { nameIn } from './actions';

interface Dated { at: number; amount: bigint; project: Project; lot: number; code: string }
interface Unpaid { amount: bigint; project: Project; lot: number; payer: string }

interface Received { at: number; amount: string; projectId: string; project: string; lot: number; seq: number; waiting: boolean }

async function read(company: Company): Promise<{ dated: Dated[]; waiting: Unpaid[]; received: Received[] }> {
  // What has arrived is worked out by the service from the record; without it the page still shows the rest.
  const received = await call<{ received: Received[] }>('GET', `/v1/me/money?companyId=${encodeURIComponent(company.id)}`)
    .then((m) => m.received, () => []);
  const listed = (await projects.list()).items.filter((p) => p.state === 'open');
  const dated: Dated[] = [];
  const waiting: Unpaid[] = [];
  const now = Math.floor(Date.now() / 1000);
  await Promise.all(listed.map(async ({ id }) => {
    const project = await projects.get(id);
    const s = await readSnapshot(project.site!);
    const names = Object.fromEntries(project.parties.filter((p) => p.account).map((p) => [p.account!, p.name]));
    const mine = (lot: number) => lotById(s, lot)?.terms.payee === company.account;
    for (const item of calendar(s, now)) {
      // A claim waiting or contested is not money on its way to anybody.
      if (mine(item.lot) && item.code !== 'answerEnd' && item.code !== 'decideEnd') {
        dated.push({ at: item.at, amount: item.amount, project, lot: item.lot, code: item.code });
      }
    }
    const apps: Application[] = (await supportsChainPay(project.site!)) ? await projects.applications(id) : [];
    for (const a of apps) {
      if (mine(a.lot)) waiting.push({ amount: BigInt(a.least), project, lot: a.lot, payer: nameIn(names, lotById(s, a.lot)!.payer) });
    }
  }));
  return { dated: dated.sort((a, b) => a.at - b.at), waiting, received };
}

export function Money({ company }: { company: Company }) {
  const load = useLoad(`money.${company.id}`, () => read(company), 60_000);
  return (
    <>
      <Head title={t('nav.money')} sub={<bdi>{company.name}</bdi>} />
      <Gate load={load}>
        {({ dated, waiting, received }) => {
          const next = dated[0];
          const last = received.find((r) => !r.waiting);
          if (!next && !last && waiting.length === 0) return <Empty icon="coin" title={t('money.empty')} text={t('money.emptyHint')} />;
          return (
            <>
              {last && (
                <div className="paid-hero">
                  <i className="bigsign" aria-hidden="true" />
                  <small>{t('money.lastPaid', { when: dateTime(last.at) })}</small>
                  <strong className="num">+{money(BigInt(last.amount))}</strong>
                  <small><Name>{last.project}</Name> · {t('testnet')}</small>
                </div>
              )}
              {next && (
                <div className="card sum-up">
                  <small>{t('money.next', { date: date(next.at) })}</small>
                  <strong className="num">{money(dated.filter((d) => date(d.at) === date(next.at)).reduce((sum, d) => sum + d.amount, 0n))}</strong>
                  <small>{t('money.byContract')} · {t('testnet')}</small>
                </div>
              )}
              {received.length > 1 && (
                <Section title={t('money.received')}>
                  <ul className="rows">
                    {received.map((r) => (
                      <RowLink key={`${r.projectId}.${r.seq}.${r.lot}`} to={`/projects/${r.projectId}/lots/${r.lot}`} icon="coin"
                        title={<Name>{r.project}</Name>} sub={dateTime(r.at)} end={<span className="num">+{money(BigInt(r.amount))}</span>} />
                    ))}
                  </ul>
                </Section>
              )}
              {dated.length > 0 && (
                <Section title={t('money.dated')}>
                  <ul className="rows">
                    {dated.map((d, i) => (
                      <RowLink key={i} to={`/projects/${d.project.id}/lots/${d.lot}`} icon="clock" title={date(d.at)}
                        sub={<><Name>{d.project.name}</Name> · {t(`next.${d.code}` as 'next.longStop', { amount: money(d.amount) })}</>}
                        end={<span className="num">{money(d.amount)}</span>} />
                    ))}
                  </ul>
                </Section>
              )}
              {waiting.length > 0 && (
                <Section title={t('money.waiting')}>
                  <ul className="rows">
                    {waiting.map((w) => (
                      <RowLink key={`${w.project.id}.${w.lot}`} to={`/projects/${w.project.id}/applications/${w.lot}`} icon="file"
                        title={<Name>{w.project.name}</Name>} sub={t('money.on', { name: w.payer })} end={<span className="num">{money(w.amount)}</span>} />
                    ))}
                  </ul>
                </Section>
              )}
            </>
          );
        }}
      </Gate>
    </>
  );
}
