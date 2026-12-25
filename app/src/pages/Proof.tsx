/** One payment or entry, for anybody: no sign-in, no names. The record is recomputed in this browser and
 *  compared with the contract, so nobody has to believe us. */
import type { ReactNode } from 'react';
import { readSnapshot } from '../chain/chain';
import { addressUrl, chainConfig, txUrl } from '../chain/config';
import { paidChain } from '../chain/pay';
import { loadRecord, type Record_ } from '../chain/record';
import type { Snapshot } from '../chain/types';
import { t } from '../i18n';
import { dateTime, hex, money } from '../i18n/format';
import { useLoad } from '../state/load';
import { Cascade } from '../ui/Cascade';
import { Icon } from '../ui/Icon';
import { Gate, Head, Terms } from '../ui/parts';
import { drops } from './drops';
import { sentence } from './Record';
import { sampleNames } from './sampleNames';

const short = (address: string) => `${address.slice(0, 6)}…${address.slice(-6)}`;

function Body({ s, record, seq }: { s: Snapshot; record: Record_; seq: number }) {
  const entry = record.entries.find((e) => e.seq === seq);
  if (!entry) return <p className="notice bad" role="alert">{t('notFound')}</p>;
  const chain = entry.kind === 'chain_paid' ? paidChain(entry) : undefined;
  const top = s.lots.find((l) => l.id === entry.lot);
  const names = s.address === chainConfig().sampleSite ? sampleNames(s) : {};
  return (
    <>
      {chain ? (
        <Cascade phase="landed" total={chain.total} payer={top ? names[top.payer] ?? short(top.payer) : ''} drops={drops(s, chain.shares, names, undefined, entry.lot)}
          foot={<span>{t(chain.shares.length === 1 ? 'pay.oneTransactionOne' : 'pay.oneTransaction', { n: chain.shares.length, when: dateTime(entry.at) })} · {t('testnet')}</span>} />
      ) : (
        <div className="card sum-up">
          <strong>{sentence(entry)}</strong>
          <small>{dateTime(entry.at)} · {t('testnet')}</small>
        </div>
      )}
      <p className={record.matches ? 'notice good' : 'notice bad'} role="status">
        <Icon name={record.matches ? 'check' : 'alert'} />
        <span>{t(record.matches ? 'rec.matches' : record.complete ? 'rec.mismatch' : 'rec.incomplete')}</span>
      </p>
      <Terms rows={[
        [t('proof.entry'), `${entry.seq} / ${s.state.seq}`],
        ...(chain ? ([[t('front.paid'), money(chain.total)]] as [string, string][]) : []),
        [t('proof.contract'), <a key="c" href={addressUrl(s.address)} target="_blank" rel="noreferrer" dir="ltr">{short(s.address)}</a>],
        [t('proof.hash'), <code key="h" dir="ltr">{hex(s.state.tip).slice(0, 24)}</code>],
        ...(entry.tx ? ([[t('sign.proof'), <a key="t" href={txUrl(entry.tx)} target="_blank" rel="noreferrer" dir="ltr">{short(entry.tx)}</a>]] as [string, ReactNode][]) : []),
      ]} />
    </>
  );
}

export function Proof({ site, seq }: { site: string; seq: number }) {
  const snapshot = useLoad(`chain.${site}`, () => readSnapshot(site));
  const record = useLoad(snapshot.data ? `record.${site}.${snapshot.data.state.seq}` : undefined, () => loadRecord(snapshot.data!));
  return (
    <div className="paypage">
      <Head title={t('proof.title')} />
      <Gate load={snapshot}>
        {(s) => <Gate load={record}>{(r) => <Body s={s} record={r} seq={seq} />}</Gate>}
      </Gate>
    </div>
  );
}
