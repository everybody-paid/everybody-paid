/** Every entry of a project, recomputed in this browser against the tip in the contract, with the papers. */
import { Button } from '@astryxdesign/core/Button';
import { useState } from 'react';
import { files } from '../api';
import { call, sentenceOf } from '../api/http';
import type { Bundle } from '../api/types';
import { txUrl } from '../chain/config';
import { paidChain } from '../chain/pay';
import { loadRecord } from '../chain/record';
import { CaseKind, type Entry, type Snapshot } from '../chain/types';
import { known, t } from '../i18n';
import { dateTime, hex, money } from '../i18n/format';
import { useLoad } from '../state/load';
import { Link } from '../state/router';
import { Icon } from '../ui/Icon';
import { Gate, Head, Name, Waiting } from '../ui/parts';
import { useProject } from './useProject';

const CERTIFICATES = ['certified', 'certified_by_silence', 'completed_by_date'];
const AMOUNT_AT: Record<string, number> = { applied: 1, paid_early: 0, certified: 0, certified_by_silence: 1, completed_by_date: 1, claimed: 1, lot_approved: 0, released: 0, refunded: 0, payout_failed: 0, claim_decided: 1, answered: 1 };

export function sentence(e: Entry): string {
  const key = known(`entry.${e.kind}`);
  const name = key ? t(key) : e.kind;
  if (e.kind === 'invoice_paid') {
    const [gross = 0n, net = 0n, kept = 0n] = e.amounts;
    return `${name}: ${t('entry.invoiceDetail', { gross: money(gross), net: money(net), kept: money(kept) })}`;
  }
  if (e.kind === 'chain_paid') {
    const { total, shares } = paidChain(e);
    return `${name}: ${t('pay.oneTransactionShort', { n: shares.length, amount: money(total) })}`;
  }
  const at = AMOUNT_AT[e.kind];
  return at !== undefined && e.amounts[at] !== undefined ? `${name}: ${money(e.amounts[at]!)}` : name;
}

function download(name: string, text: string) {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}

/** The files behind a fingerprint, asked for when somebody wants them. */
function Files({ doc }: { doc: string }) {
  const [bundle, setBundle] = useState<Bundle>();
  const [error, setError] = useState('');
  if (!bundle) {
    return (
      <>
        <button type="button" className="linkish" onClick={() => void files.get(doc).then(setBundle, (e) => setError(sentenceOf(e)))}>{t('rec.files')}</button>
        {error && <small role="alert">{error}</small>}
      </>
    );
  }
  const note = (JSON.parse(bundle.manifest) as { note?: string }).note;
  return (
    <div className="stack tight">
      {note && <p><Name>{note}</Name></p>}
      {bundle.files.map((f) => <a key={f.id} href={files.url(f.id)} download><Icon name="file" size={14} /> <Name>{f.name ?? f.type}</Name></a>)}
    </div>
  );
}

export function RecordList({ s, projectId }: { s: Snapshot; projectId?: string }) {
  const load = useLoad(`record.${s.address}.${s.state.seq}`, () => loadRecord(s));
  return (
    <Gate load={load}>
      {(record) => (
        <>
          <p className={record.matches ? 'notice good' : 'notice bad'} role="status">
            <Icon name={record.matches ? 'check' : 'alert'} />
            <span>{t(record.matches ? 'rec.matches' : record.complete ? 'rec.mismatch' : 'rec.incomplete')}</span>
            <code dir="ltr">{hex(s.state.tip).slice(0, 16)}</code>
          </p>
          <div className="actions">
            {projectId && <Button label={t('rec.statement')} icon={<Icon name="download" />} href={`/v1/projects/${projectId}/statement.pdf`} />}
            <Button label={t('rec.data')} icon={<Icon name="download" />} onClick={() =>
              void call<unknown>('GET', `/v1/sites/${s.address}/statement.json`).then(
                (body) => download('statement.json', JSON.stringify(body, null, 1)),
                () => download('statement.json', JSON.stringify(
                  { site: s.address, terms: { ...s.terms, deed: hex(s.terms.deed), vault: s.terms.vault ?? null }, entries: record.entries.map(({ tx: _, ...e }) => e), tip: hex(s.state.tip) },
                  (_, v) => (typeof v === 'bigint' ? Number(v) : v), 1)),
              )} />
            {s.cases.filter((c) => projectId && c.kind === CaseKind.Claim).map((c) => (
              <Button key={c.id} label={`${t('rec.claim')} ${c.id}`} variant="ghost" href={`/v1/projects/${projectId}/claims/${c.id}.pdf`} />
            ))}
          </div>
          {record.entries.length === 0 ? <p className="muted">{t('rec.empty')}</p> : (
            <ol className="timeline entries">
              {[...record.entries].reverse().map((e) => (
                <li key={e.seq}>
                  <time dateTime={new Date(Number(e.at) * 1000).toISOString()}>{dateTime(e.at)}</time>
                  <div>
                    <span>{sentence(e)}</span>
                    <small><Name>{s.lots.find((l) => l.id === e.lot)?.terms.label ?? s.terms.title}</Name></small>
                    <span className="links">
                      <Link to={`/proof/${s.address}/${e.seq}`}>{t('proof.title')}</Link>
                      {e.tx && <a href={txUrl(e.tx)} target="_blank" rel="noreferrer">{t('sign.proof')} <Icon name="external" size={12} /></a>}
                      {projectId && CERTIFICATES.includes(e.kind) && <a href={`/v1/projects/${projectId}/certificates/${e.seq}.pdf`}>{t('rec.certificate')}</a>}
                      {projectId && /[^0]/.test(e.doc) && <Files doc={e.doc} />}
                    </span>
                  </div>
                </li>
              ))}
            </ol>
          )}
        </>
      )}
    </Gate>
  );
}

export function RecordPage({ id }: { id: string }) {
  const view = useProject(id);
  return (
    <>
      <Head title={t('rec.title')} back={`/projects/${id}`} backLabel={view.project.data?.name} />
      <Gate load={view.chain}>{(s) => <RecordList s={s} projectId={id} />}</Gate>
      {!view.chain.data && view.chain.loading && <Waiting text={t('rec.checking')} />}
    </>
  );
}
