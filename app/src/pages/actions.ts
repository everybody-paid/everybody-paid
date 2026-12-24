/** One description for each thing that can be signed on a contract. */
import type { Possible } from '../chain/rules';
import { lastDay, lotById, split } from '../chain/rules';
import type { Who } from '../chain/send';
import type { Lot, Snapshot } from '../chain/types';
import { Problem } from '../api/http';
import { t } from '../i18n';
import { date, dateTime, hex, money, parseAmount, percent } from '../i18n/format';
import { createElement } from 'react';
import { Doc, Papers } from '../ui/Papers';
import type { ActionSpec, Field } from '../ui/SignSheet';

export type ActionName = Possible['action'];
export const actionLabel = (action: ActionName) => t(`act.${action}`);

const amountOf = (text: string | undefined, zeroAllowed = false): bigint => {
  const amount = parseAmount(text ?? '');
  if (amount === null || (!zeroAllowed && amount === 0n)) throw new Problem('amount', 'amount');
  return amount;
};

export interface Context {
  s: Snapshot;
  lot: Lot;
  who: Who;
  projectId: string;
  names: Record<string, string>;
  balance: bigint | undefined;
  /** Invoices already paid on this contract, to warn before the same one is paid again. */
  paidBefore?: { gross: bigint; at: number }[];
}

export const nameIn = (names: Record<string, string>, address: string) => names[address] ?? `${address.slice(0, 4)}…${address.slice(-4)}`;

/** What a contractor agrees to: who can decide against him, and by when his money is somebody's. */
export function contractTerms({ s, lot, names }: Pick<Context, 's' | 'lot' | 'names'>): [string, string][] {
  return [
    [t('preview.lastDay'), date(lastDay(s, lot))],
    [t('preview.certifier'), nameIn(names, lot.terms.certifier)],
    [t('preview.adjudicators'), s.terms.adjudicators.map((a) => nameIn(names, a)).join(', ')],
    [t('preview.rate'), percent(lot.terms.rate_bps)],
    [t('preview.first'), percent(lot.terms.first_bps)],
    [t('preview.longStop'), date(lot.terms.long_stop)],
  ];
}

export function actionSpec(ctx: Context, possible: Possible): ActionSpec {
  const { s, lot, who, projectId } = ctx;
  const { action, caseId } = possible;
  const c = s.cases.find((x) => x.id === caseId);
  const id = lot.id;
  const paper = (kind: string) => ({ projectId, lot: id, kind });
  const note = (label = t('field.note')): Field => ({ name: 'note', label, type: 'note' });
  const amount = (label: string, initial?: string): Field => ({ name: 'amount', label, type: 'amount', initial });
  const call = (fn: string, args: Record<string, unknown>) => ({ contract: s.address, kind: 'site' as const, fn, args });
  const spec = (over: Partial<ActionSpec> & Pick<ActionSpec, 'money' | 'request'>): ActionSpec => ({
    key: `${s.address}:${id}:${action}${caseId ?? ''}`,
    title: actionLabel(action),
    confirm: t('sign.button'),
    who,
    ...over,
  });

  const read = (kinds: string[], caseId?: number) => createElement(Papers, { site: s.address, lot: id, kinds, caseId });

  switch (action) {
    case 'accept':
      return spec({ money: t('money.accept'), details: contractTerms(ctx), papers: createElement(Doc, { doc: hex(lot.terms.deed), title: t('offer.agreement') }), request: () => call('accept_lot', { lot: id, payout: who.account }) });
    case 'withdraw':
      return spec({ money: t('money.withdraw'), request: () => call('withdraw_offer', { lot: id }) });
    case 'approve':
      return spec({ money: t('money.approve'), fields: [amount(t('field.limit'))], request: (v) => call('approve_lot', { lot: id, limit: amountOf(v.amount) }) });
    case 'pay': {
      const number = lot.invoices + 1;
      return spec({
        key: `${s.address}:${id}:pay${number}`,
        title: t('pay.title', { n: number }),
        money: t('pay.money'),
        confirm: t('pay.sign'),
        fields: [amount(t('pay.gross')), { name: 'note', label: t('pay.theirNumber'), type: 'text' }],
        paper: paper('invoice'),
        invoice: { site: s.address, lot: id, number },
        preview: (v) => {
          const gross = parseAmount(v.amount ?? '') ?? 0n;
          const p = split(s, lot, gross, Math.floor(Date.now() / 1000));
          const total = p.net + p.fromPayer;
          return [
            [t('pay.now'), money(p.net)],
            [t('pay.aside'), money(p.holdback)],
            ...(p.fromAbove > 0n ? ([[t('pay.above'), money(p.fromAbove)], [t('pay.add'), money(p.fromPayer)]] as [string, string][]) : []),
            [t('pay.total'), money(total)],
            ...(ctx.paidBefore ?? []).filter((b) => b.gross === gross).slice(-1)
              .map((b): [string, string] => [t('pay.careful'), t('pay.sameAmount', { when: dateTime(b.at) })]),
            ...(ctx.balance !== undefined && total > ctx.balance ? ([[t('co.balance'), `${money(ctx.balance)} · ${t('pay.short')}`]] as [string, string][]) : []),
          ];
        },
        request: (v, doc) => call('pay_invoice', { lot: id, number, gross: amountOf(v.amount), doc }),
      });
    }
    case 'report':
      return spec({ money: t('money.report'), fields: [note()], paper: paper('completion'), request: (_, doc) => call('apply_completion', { lot: id, doc }) });
    case 'certify':
      return spec({ money: t('money.certify'), papers: read(['completion_applied', 'rejection_contested']), fields: [note()], paper: paper('certificate'), request: (_, doc) => call('certify', { lot: id, doc }) });
    case 'reject':
      return spec({ money: t('money.reject'), papers: read(['completion_applied']), fields: [note(t('field.noteReason'))], paper: paper('rejection'), request: (v, doc) => {
        if (!v.note?.trim()) throw new Problem('required', 'reason');
        return call('reject', { lot: id, doc });
      } });
    case 'contest':
      return spec({ money: t('money.contest'), papers: read(['rejected']), fields: [note()], paper: paper('completion'), request: (_, doc) => call('contest_rejection', { lot: id, doc }) });
    case 'claim':
      return spec({ money: t('money.claim'), fields: [amount(t('field.amount')), note()], paper: paper('claim'), request: (v, doc) => call('claim', { lot: id, by: who.account, amount: amountOf(v.amount), doc }) });
    case 'answer':
      return spec({
        money: t('money.answer'), details: [[t('lot.claimed'), money(c!.amount)]], papers: read(['claimed'], c!.id),
        fields: [amount(t('field.accept', { max: money(c!.amount) }), '0'), note()], paper: paper('answer'),
        request: (v, doc) => call('answer', { case: c!.id, accept: amountOf(v.amount, true), doc }),
      });
    case 'withdrawClaim':
      return spec({ money: t('money.withdrawClaim'), request: () => call('withdraw_claim', { case: c!.id }) });
    case 'decide':
      return spec({
        money: t('money.decide'), details: [[t('lot.claimed'), money(c!.amount)]], papers: read(['claimed', 'answered'], c!.id),
        fields: [amount(t('field.award', { max: money(c!.amount) }), '0'), note(t('field.noteReason'))], paper: paper('decision'),
        request: (v, doc) => call('decide_claim', { case: c!.id, award: amountOf(v.amount, true), doc }),
      });
    case 'decideCompletion':
      return spec({
        money: t('money.decideCompletion'), papers: read(['completion_applied', 'rejected', 'rejection_contested']),
        fields: [{ name: 'done', label: actionLabel(action), type: 'select', options: [['yes', t('field.finished')], ['no', t('field.notFinished')]] }, note(t('field.noteReason'))],
        paper: paper('decision'),
        request: (v, doc) => call('decide_completion', { case: c!.id, complete: v.done === 'yes', doc }),
      });
    case 'release':
      return spec({ money: t('money.release'), details: [[t('lot.due'), money(lot.due)]], request: () => call('release', { lot: id }) });
    case 'refund':
      return spec({ money: t('money.refund'), fields: [amount(t('field.amount')), note()], paper: paper('refund'), request: (v, doc) => call('refund', { lot: id, amount: amountOf(v.amount), doc }) });
    case 'offerBelow':
      throw new Error(`${lotById(s, id)?.id} is offered on its own page`);
  }
}
