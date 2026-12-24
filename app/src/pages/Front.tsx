/** The first ten seconds: the name, the line, and the chain with a real payment running down it. Anybody may
 *  press it, without signing in. Figures are those of a payment on the test network, or there are none.
 *  Free of the Stellar SDK: this is the first load. */
import { Button } from '@astryxdesign/core/Button';
import { useEffect, useRef, useState } from 'react';
import { call, sentenceOf } from '../api/http';
import type { SamplePaid, SampleState } from '../api/types';
import { txUrl } from '../chain/config';
import { t } from '../i18n';
import { money } from '../i18n/format';
import { go, Link } from '../state/router';
import { play } from '../ui/heroChain';
import { Icon } from '../ui/Icon';

const SOURCE = 'https://www.gov.wales/wppn-010-project-bank-accounts-html';
const NAMES = ['front.main', 'front.sub1', 'front.sub2'] as const;

/** Lots 1 to 3 of the sample: the builder, the electrician, the painter. */
function figures(paid: SamplePaid) {
  const of = (lot: number) => paid.companies.find((c) => c.lot === lot);
  const lines = [of(1), of(2), of(3)];
  if (lines.some((line) => !line)) return null;
  // The builder keeps the others' parts too: they are theirs, so his own is what is left after them.
  const passed = BigInt(lines[1]!.from_above) + BigInt(lines[2]!.from_above);
  return {
    total: money(BigInt(lines[0]!.gross)),
    amounts: lines.map((line) => money(BigInt(line!.cash))),
    kept: lines.map((line, i) => money(BigInt(line!.holdback) - (i === 0 ? passed : 0n))),
    weights: lines.map((line) => Number(BigInt(line!.cash) / 10_000_000n)),
  };
}

function Picture() {
  const node = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<SampleState>();
  const [sending, setSending] = useState(false);
  const [mine, setMine] = useState<SamplePaid>();
  const [trouble, setTrouble] = useState('');
  const paid = mine ?? state?.last ?? undefined;
  const data = paid && !sending ? figures(paid) : null;

  // Until the next payment is ready, ask again every few seconds.
  useEffect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const ask = async () => {
      const next = await call<SampleState>('GET', '/v1/sample').catch(() => undefined);
      if (stopped) return;
      if (next) setState(next);
      timer = setTimeout(ask, next?.ready ? 30_000 : 4_000);
    };
    void ask();
    return () => { stopped = true; clearTimeout(timer); };
  }, [mine]);

  const key = data ? `${paid!.seq}.${data.total}` : 'none';
  useEffect(() => {
    if (!node.current) return;
    const names = NAMES.map((name) => t(name));
    return play(node.current, {
      parties: names.map((name, i) => ({ name, weight: data?.weights[i] ?? [5, 3, 2][i]! })),
      labels: { client: t('front.client'), pay: t('front.pay'), paid: t('front.paid'), together: t('front.together'), kept: t('front.kept'), picture: t('front.line') },
      data,
    });
    // The picture restarts only when the figures change.
  }, [key]);

  const press = async () => {
    setSending(true);
    setTrouble('');
    try {
      setMine(await call<SamplePaid>('POST', '/v1/sample/pay', {}));
      setState((s) => (s ? { ...s, ready: false } : s));
    } catch (error) {
      setTrouble(sentenceOf(error));
    } finally {
      setSending(false);
    }
  };

  return (
    <div className="stage">
      <div ref={node} />
      <button type="button" className="press" disabled={sending || !state?.ready} onClick={() => void press()}>
        {sending ? t('front.sending') : state?.ready ? t('front.press') : t('front.preparing')}
      </button>
      <p className="proof" role="status">
        {trouble && <span className="bad">{trouble}</span>}
        {paid && state?.site && !sending && (
          <>
            <span>
              {mine ? t('front.yours', { s: ((mine.milliseconds ?? 0) / 1000).toFixed(1) }) : t('front.replay')}
            </span>
            <a href={txUrl(paid.tx)} target="_blank" rel="noreferrer">
              <code dir="ltr">{paid.tx.slice(0, 8)}…{paid.tx.slice(-6)}</code> <Icon name="external" size={12} />
            </a>
            <Link to={`/proof/${state.site}/${paid.seq}`}>{t('pay.proof')} <Icon name="next" size={13} /></Link>
          </>
        )}
      </p>
    </div>
  );
}

/** The name set as on the cover: two lines, the sign beside the second. */
function Title() {
  const [first, ...rest] = t('brand').split(' ');
  return (
    <h1 tabIndex={-1} aria-label={t('brand')}>
      <span>{first}</span>
      <span className="last">{rest.join(' ')}.<i className="bigsign" aria-hidden="true" /></span>
    </h1>
  );
}

export function Front() {
  return (
    <div className="front">
      <div className="pitch">
        <Title />
        <p className="line">{t('front.line')}</p>
        <div className="actions">
          <Button label={t('front.start')} variant="primary" size="lg" onClick={() => go('/sign-in')} />
          <Button label={t('front.sample')} variant="ghost" size="lg" onClick={() => go('/sample')} />
        </div>
        <p className="aside">{t('front.bank')} <a className="source-link" href={SOURCE} target="_blank" rel="noreferrer">{t('front.source')} <Icon name="external" size={12} /></a></p>
      </div>
      <Picture />
    </div>
  );
}
