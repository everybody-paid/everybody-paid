/** Everything that is signed goes through here: what happens to the money, the fields, the files, one touch.
 *  Offline the entries are kept on the device; a signature without an answer is looked up, not repeated. */
import { Button } from '@astryxdesign/core/Button';
import { Dialog } from '@astryxdesign/core/Dialog';
import { type FormEvent, type ReactNode, useEffect, useState } from 'react';
import { chainRoutes } from '../api';
import { call, Problem } from '../api/http';
import { readSnapshot } from '../chain/chain';
import { Refused, say } from '../chain/errors';
import { txUrl } from '../chain/config';
import { type Call, fate, send, type Sent, Unanswered, type Who } from '../chain/send';
import { t } from '../i18n';
import { dropDraft, endFlight, type Flight, flightOf, readDraft, type Report, saveDraft, startFlight } from '../state/drafts';
import { useOnline } from '../state/load';
import { Icon } from './Icon';
import { Select, Terms, Waiting } from './parts';
import { bundle, type Paper } from './upload';

export interface Field {
  name: string;
  label: string;
  type: 'amount' | 'text' | 'note' | 'select';
  initial?: string;
  options?: [string, string][];
}

export interface ActionSpec {
  /** The same action on the same contract has the same key: drafts and flights are found by it. */
  key: string;
  title: string;
  money: string;
  confirm: string;
  details?: [string, string][];
  /** What the others wrote and attached: read before deciding. */
  papers?: ReactNode;
  fields?: Field[];
  paper?: Paper;
  /** Figures that follow what is typed, shown before signing. */
  preview?: (values: Record<string, string>) => [string, string][];
  invoice?: { site: string; lot: number; number: number };
  /** Runs as soon as the network has it, so that the page can show the money arriving. */
  done?: () => void;
  who: Who;
  /** Throws a sentence for a wrong entry; otherwise the call to sign. */
  request: (values: Record<string, string>, doc: Uint8Array) => Call | Promise<Call>;
  /** Tells the service what the chain did. Kept and repeated if the connection drops here. */
  after?: (sent: Sent) => Report;
}

/** A repeated report of something the service already knows is no failure. */
async function report(to: Report) {
  await call(to.method ?? 'POST', to.path, to.body).catch((e: unknown) => {
    if (!(e instanceof Problem && (e.code === 'exists' || e.code === 'used'))) throw e;
  });
}

type Phase = 'form' | 'uploading' | 'signing' | 'sending' | 'done' | 'pending';

async function settle(flight: Flight): Promise<'done' | 'failed' | 'unknown'> {
  if (flight.invoice) {
    const s = await readSnapshot(flight.invoice.site);
    if ((s.lots.find((l) => l.id === flight.invoice!.lot)?.invoices ?? 0) >= flight.invoice.number) return 'done';
  }
  if (flight.hash) return fate(flight.hash);
  // A signature is good for ten minutes; after that an unseen transaction can never arrive.
  return Date.now() - flight.at > 11 * 60_000 ? 'failed' : 'unknown';
}

export function SignSheet({ spec, onClose }: { spec: ActionSpec; onClose: (changed: boolean) => void }) {
  const online = useOnline();
  const [values, setValues] = useState<Record<string, string>>(() =>
    Object.fromEntries((spec.fields ?? []).map((f) => [f.name, f.initial ?? f.options?.[0]?.[0] ?? ''])));
  const [chosen, setChosen] = useState<File[]>([]);
  const [phase, setPhase] = useState<Phase>(() => (flightOf(spec.key) ? 'pending' : 'form'));
  const [error, setError] = useState('');
  const [note, setNote] = useState('');
  const [hash, setHash] = useState<string>();
  const busy = phase === 'uploading' || phase === 'signing' || phase === 'sending';

  const finish = async (sent: Sent) => {
    setHash(sent.hash);
    const after = spec.after?.(sent);
    if (after) {
      startFlight(spec.key, { hash: sent.hash, at: Date.now(), after });
      await report(after);
    }
    endFlight(spec.key);
    await dropDraft(spec.key);
    setPhase('done');
    spec.done?.();
  };

  const look = async () => {
    const flight = flightOf(spec.key);
    if (!flight) return setPhase('form');
    setError('');
    try {
      const found = await settle(flight);
      if (found === 'unknown') return;
      if (found === 'done') {
        if (flight.after) await report(flight.after);
        setHash(flight.hash);
        setNote(t('sign.found'));
        await dropDraft(spec.key);
        setPhase('done');
        spec.done?.();
      } else {
        setNote(t('sign.notFound'));
        setPhase('form');
      }
      endFlight(spec.key);
    } catch (e) {
      setError(say(e));
    }
  };

  useEffect(() => {
    if (flightOf(spec.key)) return void look();
    void readDraft(spec.key).then((draft) => {
      if (!draft) return;
      setValues((old) => ({ ...old, ...draft.values }));
      setChosen(draft.files);
      setNote(t('restored'));
    });
  }, [spec.key]); // eslint-disable-line react-hooks/exhaustive-deps

  const keepForLater = async () => {
    await saveDraft(spec.key, { values, files: chosen, label: spec.title, path: location.pathname });
    setNote(t('savedLater'));
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!online) return void keepForLater();
    setError('');
    setNote('');
    let report_: Report | undefined;
    let landed = false;
    try {
      // Checked before anything is uploaded, so a wrong amount costs nothing.
      await spec.request(values, new Uint8Array(32));
      setPhase('uploading');
      const doc = await bundle(spec.paper, values.note ?? '', chosen);
      const request = await spec.request(values, doc);
      // Somebody of the company may have sent the same thing a moment ago, or this person before a reload.
      if (request.kind === 'site') {
        const sent = await chainRoutes.submissions(request.contract).then((p) => p.items, () => []);
        const lot = request.args?.lot ?? null;
        if (sent.some((x) => x.state === 'sent' && x.fn === request.fn && x.lot === lot)) throw new Refused(t('sign.busy'));
      }
      const sent = await send(spec.who, request, (stage, result) => {
        setPhase(stage);
        if (stage === 'sending') {
          // The result is known from the simulation, so a lost answer can still be reported later.
          report_ = spec.after?.({ hash: '', result });
          startFlight(spec.key, { invoice: spec.invoice, at: Date.now(), after: report_ });
        }
      });
      landed = true;
      await finish(sent);
    } catch (e) {
      if (e instanceof Unanswered) {
        startFlight(spec.key, { hash: e.hash, invoice: spec.invoice, at: Date.now(), after: report_ });
        setPhase('pending');
        return;
      }
      // It is on the chain and only the report to the service is left.
      if (landed && flightOf(spec.key)) return setPhase('pending');
      endFlight(spec.key);
      setError(say(e));
      setPhase('form');
    }
  };

  const set = (name: string) => (value: string) => setValues((old) => ({ ...old, [name]: value }));

  return (
    <Dialog isOpen onOpenChange={(open) => !open && !busy && onClose(phase === 'done' || phase === 'pending')} width={460} maxHeight="92dvh" purpose="form">
      <form className="sheet" onSubmit={submit} aria-label={spec.title} noValidate>
        <h2 dir="auto">{spec.title}</h2>
        <p className="money-note"><Icon name="lock" size={16} /> {spec.money}</p>
        {phase !== 'done' && spec.details && <Terms rows={spec.details} />}
        {phase === 'form' && spec.papers}
        {phase === 'form' && (
          <>
            {spec.fields?.map((f) =>
              f.type === 'select' ? (
                <Select key={f.name} label={f.label} options={f.options ?? []} value={values[f.name]} onChange={(e) => set(f.name)(e.target.value)} />
              ) : f.type === 'note' ? (
                <label key={f.name} className="field">
                  <span>{f.label}</span>
                  <textarea dir="auto" rows={3} maxLength={2000} value={values[f.name] ?? ''} onChange={(e) => set(f.name)(e.target.value)} />
                </label>
              ) : (
                <label key={f.name} className={f.type === 'amount' ? 'field amount' : 'field'}>
                  <span>{f.label}</span>
                  <input dir="auto" inputMode={f.type === 'amount' ? 'decimal' : 'text'} value={values[f.name] ?? ''} onChange={(e) => set(f.name)(e.target.value)} />
                </label>
              ))}
            {spec.preview && <div aria-live="polite"><Terms rows={spec.preview(values)} /></div>}
            {spec.paper && (
              <div className="field">
                <label className="drop">
                  <Icon name="camera" />
                  <span>{t('field.files')}</span>
                  <input type="file" multiple accept="application/pdf,image/jpeg,image/png,image/webp" className="sr"
                    onChange={(e) => setChosen([...chosen, ...Array.from(e.target.files ?? [])].slice(0, 10))} />
                </label>
                <small className="muted">{t('field.filesHint')}</small>
                <ul className="chips">
                  {chosen.map((file, i) => (
                    <li key={`${file.name}${i}`}>
                      <Icon name="file" size={14} /> <span dir="auto">{file.name}</span>
                      <button type="button" aria-label={`${t('remove')} ${file.name}`} onClick={() => setChosen(chosen.filter((_, j) => j !== i))}>×</button>
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </>
        )}
        <div aria-live="polite">
          {note && <p className="muted">{note}</p>}
          {error && <p className="notice bad" role="alert">{error}</p>}
          {busy && <Waiting text={t(`sign.${phase}`)} />}
          {phase === 'pending' && <p className="notice">{t('sign.pending')}</p>}
          {phase === 'done' && (
            <p className="success">
              <span className="tick"><Icon name="check" size={28} /></span>
              <b>{t('sign.done')}</b>
              {hash && <a href={txUrl(hash)} target="_blank" rel="noreferrer">{t('sign.proof')} <Icon name="external" size={13} /></a>}
            </p>
          )}
        </div>
        <div className="actions end">
          <Button label={phase === 'done' || phase === 'pending' ? t('close') : t('cancel')} variant="ghost" size="lg" isDisabled={busy}
            onClick={() => onClose(phase === 'done' || phase === 'pending')} />
          {phase === 'pending' && <Button label={t('sign.checkAgain')} variant="primary" size="lg" onClick={() => void look()} />}
          {(phase === 'form' || busy) && (
            <Button type="submit" label={online ? spec.confirm : t('saveLater')} icon={online ? <Icon name="key" /> : undefined} variant="primary" size="lg" isLoading={busy} />
          )}
        </div>
      </form>
    </Dialog>
  );
}
