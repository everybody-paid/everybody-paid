/** What was written and attached to the signatures on a contract, shown where somebody has to decide on it. */
import { paidChain } from '../chain/pay';
import { files } from '../api';
import { call } from '../api/http';
import type { Bundle } from '../api/types';
import { known, t } from '../i18n';
import { dateTime, money } from '../i18n/format';
import { useLoad } from '../state/load';
import { Icon } from './Icon';
import { Name, Section } from './parts';

export interface Signed { seq: number; at: string; kind: string; lot: number; amounts: string[]; doc: string }

/** The entries of one contract, as the service keeps them. */
export const useEntries = (site: string, lot: number) =>
  useLoad(`entries.${site}.${lot}`, async () =>
    (await call<Signed[]>('GET', `/v1/sites/${site}/entries?after=0`)).filter((e) => e.lot === lot), 10_000);

const kindName = (kind: string) => {
  const key = known(`entry.${kind}`);
  return key ? t(key) : kind;
};

const written = (doc: string) => /[^0]/.test(doc);

/** The note and the files behind one fingerprint. Nothing is shown to somebody who may not read them. */
function One({ doc, title }: { doc: string; title: string }) {
  const bundle = useLoad<Bundle>(`bundle.${doc}`, () => files.get(doc));
  if (!bundle.data) return null;
  const note = (JSON.parse(bundle.data.manifest) as { note?: string }).note;
  return (
    <div className="stack tight paper">
      <small className="muted">{title}</small>
      {note && <p><Name>{note}</Name></p>}
      {bundle.data.files.map((f) => <a key={f.id} href={files.url(f.id)} download><Icon name="file" size={14} /> <Name>{f.name ?? f.type}</Name></a>)}
    </div>
  );
}

export function Doc({ doc, title }: { doc: string; title: string }) {
  return written(doc) ? <One doc={doc} title={title} /> : null;
}

/** The signatures of these kinds, the newest last. `caseId` keeps to one claim. */
export function Papers({ site, lot, kinds, caseId }: { site: string; lot: number; kinds: string[]; caseId?: number }) {
  const entries = useEntries(site, lot);
  const shown = (entries.data ?? []).filter((e) =>
    kinds.includes(e.kind) && written(e.doc) && (caseId === undefined || e.amounts[0] === String(caseId)));
  return <>{shown.slice(-5).map((e) => <One key={e.seq} doc={e.doc} title={`${kindName(e.kind)} · ${dateTime(Number(e.at))}`} />)}</>;
}

/** What has been paid on this contract so far: its own invoices, and its share of every payment to the chain. */
export function Payments({ site, lot }: { site: string; lot: number }) {
  const entries = useLoad(`entries.${site}`, () => call<Signed[]>('GET', `/v1/sites/${site}/entries?after=0`), 10_000);
  const paid = (entries.data ?? []).flatMap((e) => {
    if (e.kind === 'invoice_paid' && e.lot === lot) {
      return [{ entry: e, title: t('pay.paid', { n: Number(e.amounts[5] ?? 0) }), gross: BigInt(e.amounts[0] ?? 0) }];
    }
    if (e.kind !== 'chain_paid') return [];
    const share = paidChain({ amounts: e.amounts.map(BigInt) }).shares.find((x) => x.lot === lot);
    return share ? [{ entry: e, title: t('entry.chain_paid'), gross: share.gross }] : [];
  });
  if (paid.length === 0) return null;
  return (
    <Section title={t('pay.before')}>
      <ul className="rows">
        {paid.reverse().map(({ entry, title, gross }) => (
          <li key={entry.seq} className="row wrap">
            <span className="grow">
              <b>{title}</b>
              <small>{dateTime(Number(entry.at))}</small>
              {entry.kind === 'invoice_paid' && <Doc doc={entry.doc} title={t('pay.file')} />}
            </span>
            <span className="end num">{money(gross)}</span>
          </li>
        ))}
      </ul>
    </Section>
  );
}
