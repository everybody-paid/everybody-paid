/** The first ten seconds: the name, the line, and the chain with a real payment running down it. Anybody may
 *  press it, without signing in. Figures are those of a payment on the test network, or there are none.
 *  Free of the Stellar SDK: this is the first load. */
import { Button } from '@astryxdesign/core/Button';
import { useEffect, useRef, useState } from 'react';
import { call, Problem, sentenceOf } from '../api/http';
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
    wallets: paid.wallets ? walletAt(paid.wallets) : undefined,
  };
}

/** A company's wallet between what it held before the payment and after it, in whole cents on the way. */
function walletAt({ before, after }: NonNullable<SamplePaid['wallets']>) {
  return (i: number, share: number) => {
    const from = BigInt(before[i]!);
    const to = BigInt(after[i]!);
    if (share >= 1) return money(to);
    const now = from + ((to - from) * BigInt(Math.round(share * 1000))) / 1000n;
    return money((now / 100_000n) * 100_000n);
  };
}

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));

/** The press. When the next round is still being prepared (another visitor was first), it waits for it. */
async function pay(): Promise<SamplePaid> {
  for (let tries = 0; ; tries += 1) {
    try {
      return await call<SamplePaid>('POST', '/v1/sample/pay', {});
    } catch (error) {
      if (tries >= 20 || !(error instanceof Problem) || error.code !== 'sample_preparing') throw error;
      await pause(3_000);
    }
  }
}

function Picture() {
  const node = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<SampleState>();
  const [sending, setSending] = useState(false);
  const [mine, setMine] = useState<SamplePaid>();
  const [trouble, setTrouble] = useState('');
  const paid = mine ?? state?.last ?? undefined;
  const figured = paid ? figures(paid) : null;
  // While a press is on its way the wallets show what they hold now, which is where the last payment left them.
  const now = figured?.wallets;
  const data = figured && sending && now ? { ...figured, wallets: (i: number) => now(i, 1) } : figured;
  const mode = sending ? 'wait' : mine ? 'once' : 'loop';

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

  const key = data ? `${mode}.${paid!.seq}.${data.total}` : mode;
  useEffect(() => {
    if (!node.current) return;
    const names = NAMES.map((name) => t(name));
    return play(node.current, {
      mode,
      done: mode === 'once',
      parties: names.map((name, i) => ({ name, weight: data?.weights[i] ?? [5, 3, 2][i]! })),
      labels: { client: t('front.client'), pay: t('front.pay'), paid: t('front.paid'), together: t('front.together'), kept: t('front.kept'), done: t('pay.everybody'), wallet: t('front.wallet'), picture: t('front.line') },
      data,
    });
    // The picture restarts only when the figures change.
  }, [key]);

  const press = async () => {
    setMine(undefined);
    setSending(true);
    setTrouble('');
    try {
      setMine(await pay());
    } catch (error) {
      setTrouble(sentenceOf(error));
    } finally {
      setSending(false);
    }
  };

  return (
    <div className="stage">
      <div ref={node} />
      <button type="button" className="press" disabled={sending || !state?.site || state.spent} onClick={() => void press()}>
        {sending ? t('front.sending') : state?.spent ? t('front.spent') : !state?.site ? t('front.preparing') : mine ? t('front.again') : t('front.press')}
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
