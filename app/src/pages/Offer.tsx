/** A contract offer in two moves: fill in and save, then read what it means before signing. */
import { Button } from '@astryxdesign/core/Button';
import { TextInput } from '@astryxdesign/core/TextInput';
import { type FormEvent, useEffect, useState } from 'react';
import { projects } from '../api';
import { Problem, sentenceOf } from '../api/http';
import type { LotBody, LotDraft, Preview, Project } from '../api/types';
import { secondsPerDay } from '../chain/config';
import { known, t } from '../i18n';
import { cutBytes, date, percent, unhex } from '../i18n/format';
import { go } from '../state/router';
import { useSession } from '../state/session';
import { Gate, Head, Name, Select, Terms } from '../ui/parts';
import { type ActionSpec, SignSheet } from '../ui/SignSheet';
import { bundle } from '../ui/upload';
import { CopyLink } from './Invite';
import { useProject, type ProjectView } from './useProject';

const MAIL = '+mail';
const isoIn = (days: number) => new Date(Date.now() + days * 86_400_000).toISOString().slice(0, 10);

function Form({ view, project, draft, parent }: { view: ProjectView; project: Project; draft?: LotDraft; parent: number | null }) {
  const { signing, company } = useSession();
  const s = view.chain.data;
  const above = parent == null ? undefined : s?.lots.find((l) => l.id === parent);
  const day = secondsPerDay();
  const others = project.parties.filter((p) => p.companyId !== company?.id && p.account && !p.roles.includes('adjudicator'));
  const choices = (list: typeof others): [string, string][] => [['', '—'], ...list.map((p): [string, string] => [p.companyId, p.name]), [MAIL, t('offer.byMail')]];
  const options = choices(others);
  // The client pays; he is nobody's contractor.
  const payees = choices(others.filter((p) => !p.roles.includes('client')));
  /** An open invitation stays selectable until it is accepted. */
  const invited = (value: string, list = options): [string, string][] => (value.startsWith('inv_') ? [...list, [value, t('offer.waiting')]] : list);
  const aboveCertifier = project.parties.find((p) => p.account && p.account === above?.terms.certifier)?.companyId;

  const [v, set] = useState({
    label: draft?.label ?? '', payee: draft?.payeeCompanyId ?? draft?.payeeInvitationId ?? '',
    certifier: draft?.certifierCompanyId ?? draft?.certifierInvitationId ?? aboveCertifier ?? '',
    payeeMail: '', certifierMail: '', rate: String(draft?.ratePct ?? 5), first: String(draft?.firstPct ?? 50),
    defects: String(draft?.defectsDays ?? (above ? Math.round(Number(above.terms.defects) / day) : 365)),
    longStop: draft ? new Date(draft.longStop * 1000).toISOString().slice(0, 10) : isoIn(540), message: '',
  });
  const [files, setFiles] = useState<File[]>([]);
  const [draftId, setDraftId] = useState(draft?.id);
  const [preview, setPreview] = useState<Preview>();
  const [links, setLinks] = useState<string[]>([]);
  const [body, setBody] = useState<LotBody>();
  const [sheet, setSheet] = useState<ActionSpec>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const change = (key: keyof typeof v) => (value: string) => (set({ ...v, [key]: value }), setPreview(undefined));
  const partyOf = (id: string) => project.parties.find((p) => p.companyId === id);
  // The page may open on what was last known; who has accepted since then takes the invitation's place.
  useEffect(() => {
    set((old) => ({
      ...old,
      payee: old.payee.startsWith('inv_') && draft?.payeeCompanyId ? draft.payeeCompanyId : old.payee,
      certifier: old.certifier.startsWith('inv_') && draft?.certifierCompanyId ? draft.certifierCompanyId : old.certifier,
    }));
  }, [draft?.payeeCompanyId, draft?.certifierCompanyId]);

  const save = async (event: FormEvent) => {
    event.preventDefault();
    setError('');
    const rate = Number(v.rate.replace(',', '.'));
    const first = Number(v.first.replace(',', '.'));
    const defects = Number(v.defects);
    const longStop = Math.floor(new Date(`${v.longStop}T23:59:59`).getTime() / 1000);
    if (!v.label.trim() || !v.payee || !v.certifier) return setError(t('err.required'));
    if (!(rate > 0 && rate <= 10) || !(first >= 0 && first <= 100) || !(Number.isInteger(defects) && defects > 0)) return setError(t('contract.2'));
    if (above && defects * day < Number(above.terms.defects)) return setError(t('preview.defects_shorter_below'));
    if (!(longStop * 1000 > Date.now())) return setError(t('preview.long_stop_past'));
    setBusy(true);
    try {
      const made: string[] = [];
      const resolve = async (choice: string, email: string, role: 'contractor' | 'certifier') => {
        if (choice !== MAIL) return choice;
        if (!/^\S+@\S+\.\S+$/.test(email.trim())) throw new Problem('email', 'email');
        const invitation = await projects.invite(project.id, { email: email.trim(), role, message: v.message.trim() || undefined, draftId });
        made.push(invitation.url);
        return invitation.id;
      };
      const payeeCompanyId = await resolve(v.payee, v.payeeMail, 'contractor');
      const certifierCompanyId = await resolve(v.certifier, v.certifierMail, 'certifier');
      const doc = await bundle(files.length ? { projectId: project.id, lot: 0, kind: 'agreement' } : undefined, '', files);
      const next: LotBody = {
        parentLot: parent, label: cutBytes(v.label, 64), payeeCompanyId, certifierCompanyId, ratePct: rate, firstPct: first, defectsDays: defects, longStop,
        agreementDoc: doc.some(Boolean) ? Array.from(doc, (b) => b.toString(16).padStart(2, '0')).join('') : draft?.agreementDoc,
      };
      if (draftId) await projects.updateDraft(project.id, draftId, next);
      else setDraftId((await projects.draft(project.id, next)).draftId);
      setLinks(made);
      setBody(next);
      set({ ...v, payee: payeeCompanyId, certifier: certifierCompanyId });
      setPreview(await projects.preview({ periods: project.periods!, adjudicators: project.adjudicators?.length ?? s!.terms.adjudicators.length, minOwnPct: project.minOwnPct, lot: next }));
    } catch (e) {
      setError(sentenceOf(e));
    } finally {
      setBusy(false);
    }
  };

  const sign = () => {
    const payee = partyOf(body!.payeeCompanyId)!;
    const certifier = partyOf(body!.certifierCompanyId)!;
    setSheet({
      key: `${s!.address}:offer:${draftId}`,
      title: t('offer.sign'),
      money: t('offer.money'),
      confirm: t('offer.sign'),
      details: [
        [t('offer.payee'), payee.name],
        [t('offer.certifier'), certifier.name],
        [t('preview.rate'), percent(body!.ratePct * 100)],
        [t('preview.lastDay'), date(preview!.lastDay)],
      ],
      who: signing!,
      request: () => ({
        contract: s!.address, kind: 'site', fn: 'offer_lot',
        args: {
          parent: parent ?? undefined,
          terms: {
            label: cutBytes(body!.label, 64), payee: payee.account!, certifier: certifier.account!,
            rate_bps: Math.round(body!.ratePct * 100), first_bps: Math.round(body!.firstPct * 100),
            defects: BigInt(body!.defectsDays * day), long_stop: BigInt(body!.longStop),
            deed: body!.agreementDoc ? unhex(body!.agreementDoc) : new Uint8Array(32),
          },
        },
      }),
      after: (sent) => ({ path: `/v1/projects/${project.id}/lots/${draftId}/sent`, body: { lot: Number(sent.result), tx: sent.hash } }),
    });
  };

  const ready = body && partyOf(body.payeeCompanyId)?.account && partyOf(body.certifierCompanyId)?.account;
  const judges = (s?.terms.adjudicators ?? []).map((a) => view.names[a] ?? a.slice(0, 6)).join(', ');

  return (
    <div className="stack">
      <form className="card stack" onSubmit={save} noValidate>
        <TextInput label={t('offer.label')} description={t('pj.publicHint')} size="lg" value={v.label} onChange={change('label')} />
        <Select label={t('offer.payee')} options={invited(v.payee, payees)} value={v.payee} onChange={(e) => change('payee')(e.target.value)} />
        {v.payee === MAIL && <TextInput label={t('offer.email')} type="email" size="lg" value={v.payeeMail} onChange={change('payeeMail')} />}
        <Select label={t('offer.certifier')} options={invited(v.certifier)} value={v.certifier} onChange={(e) => change('certifier')(e.target.value)} />
        {v.certifier === MAIL && <TextInput label={t('offer.email')} type="email" size="lg" value={v.certifierMail} onChange={change('certifierMail')} />}
        {(v.payee === MAIL || v.certifier === MAIL) && <TextInput label={t('offer.message')} size="lg" isOptional value={v.message} onChange={change('message')} />}
        <div className="pair">
          <TextInput label={t('offer.rate')} size="lg" value={v.rate} onChange={change('rate')} />
          <TextInput label={t('offer.first')} size="lg" value={v.first} onChange={change('first')} />
          <TextInput label={t('offer.defects')} size="lg" value={v.defects} onChange={change('defects')} />
          <label className="field">
            <span>{t('offer.longStop')}</span>
            <input type="date" value={v.longStop} min={isoIn(1)} onChange={(e) => change('longStop')(e.target.value)} />
          </label>
        </div>
        <label className="field">
          <span>{t('offer.agreement')}</span>
          <input type="file" accept="application/pdf,image/*" multiple onChange={(e) => setFiles(Array.from(e.target.files ?? []).slice(0, 10))} />
        </label>
        {(v.payee.startsWith('inv_') || v.certifier.startsWith('inv_')) && <p className="notice">{t('offer.pickAccepted')}</p>}
        {error && <p className="notice bad" role="alert">{error}</p>}
        <Button type="submit" label={t('offer.saveDraft')} size="lg" variant={preview ? 'secondary' : 'primary'} isLoading={busy} />
      </form>
      {links.map((url) => <CopyLink key={url} url={url} />)}
      {preview && (
        <section className="card stack" aria-live="polite">
          <h2>{t('preview.title')}</h2>
          <div>
            <p className="muted small">{t('preview.lastDay')}</p>
            <p className="big">{date(preview.lastDay)}</p>
          </div>
          <Terms rows={[
            [t('preview.certifier'), <Name key="c">{partyOf(body!.certifierCompanyId)?.name ?? v.certifierMail}</Name>],
            [t('preview.adjudicators'), <Name key="a">{judges}</Name>],
            [t('preview.rate'), percent(body!.ratePct * 100)],
            [t('preview.first'), percent(body!.firstPct * 100)],
            [t('preview.defects'), t('pj.days', { n: body!.defectsDays })],
            [t('preview.longStop'), date(body!.longStop)],
          ]} />
          {preview.warnings.map((code) => <p key={code} className="notice bad">{t(known(`preview.${code}`) ?? 'preview.other', { code })}</p>)}
          {ready ? (
            <Button label={t('offer.sign')} variant="primary" size="lg" isDisabled={!signing} onClick={sign} />
          ) : (
            <p className="notice">{t('offer.waiting')}</p>
          )}
          {!signing && <p className="muted">{t('lot.notSigner')}</p>}
        </section>
      )}
      {draftId && (
        <Button label={t('offer.delete')} variant="ghost" onClick={() => void projects.deleteDraft(project.id, draftId).then(() => go(`/projects/${project.id}`), (e) => setError(sentenceOf(e)))} />
      )}
      {sheet && <SignSheet spec={sheet} onClose={(changed) => (setSheet(undefined), changed && go(`/projects/${project.id}`))} />}
    </div>
  );
}

export function Offer({ id, draftId }: { id: string; draftId?: string }) {
  const view = useProject(id);
  const [parent] = useState(() => {
    const value = new URLSearchParams(location.search).get('parent');
    return value ? Number(value) : null;
  });
  return (
    <div className="narrow">
      <Head title={t('offer.title')} back={`/projects/${id}`} backLabel={view.project.data?.name} />
      <Gate load={view.project}>
        {(project) => (
          <Gate load={view.chain}>
            {() => {
              const draft = project.drafts?.find((d) => d.id === draftId);
              return <Form view={view} project={project} draft={draft} parent={draft ? draft.parentLot : parent} />;
            }}
          </Gate>
        )}
      </Gate>
    </div>
  );
}
