/** The passkeys on the company account, read from the account. Adding and removing one is itself signed. */
import { Button } from '@astryxdesign/core/Button';
import { useState } from 'react';
import { companies } from '../api';
import { sentenceOf } from '../api/http';
import type { Company, Device } from '../api/types';
import { ruleFor, signersOf } from '../chain/account';
import { t } from '../i18n';
import { useLoad } from '../state/load';
import { useSession } from '../state/session';
import { Icon } from '../ui/Icon';
import { Gate, Name, Section } from '../ui/parts';
import { type ActionSpec, SignSheet } from '../ui/SignSheet';

export function Keys({ company, reload }: { company: Company; reload: () => void }) {
  const { me, signing, refresh } = useSession();
  const load = useLoad(`signers.${company.account}`, async () => (await signersOf(company.account!)).map((s) => ({ rule: s.rule, credentialId: s.credentialId })));
  const [sheet, setSheet] = useState<ActionSpec>();
  const changed = () => (void load.reload(), reload(), void refresh());
  const personOf = (userId: string) => company.members.find((m) => m.userId === userId);
  const signs = (userId: string) => ['admin', 'signer'].includes(personOf(userId)?.role ?? '');
  // A further device waits; a colleague's first passkey is active for signing in but not yet on the account.
  const waiting = company.devices.filter((d) => d.userId !== me?.user.id && (d.state === 'waiting' || (d.state === 'active' && d.ruleId === null && signs(d.userId))));
  const [error, setError] = useState('');

  const account = company.account!;
  const onAccount = (key: string, title: string, money: string, fn: string, args: Record<string, unknown>, after: ActionSpec['after']): ActionSpec => ({
    key, title, money, confirm: t('sign.button'), who: signing!, after,
    request: () => ({ contract: account, kind: 'account', fn, args }),
  });

  const approve = (k: Device) => {
    // Somebody who only reads or prepares needs no key on the account: an admin approves the device.
    if (!signs(k.userId)) return void companies.approveDevice(company.id, k.passkeyId).then(changed, (e) => setError(sentenceOf(e)));
    setSheet({
      ...onAccount(`${account}:add:${k.passkeyId}`, t('co.approve'), t('co.approveText'), 'add_context_rule', ruleFor(k.publicKey, k.credentialId, k.label),
        (sent) => ({ path: `/v1/companies/${company.id}/signers`, body: { passkeyId: k.passkeyId, ruleId: Number((sent.result as { id: number }).id), tx: sent.hash } })),
      details: [[t('auth.name'), personOf(k.userId)?.name ?? ''], [t('device.label'), k.label]],
    });
  };

  const remove = (rule: number, passkeyId: string | undefined) => setSheet(
    onAccount(`${account}:remove:${rule}`, t('co.removeKey'), t('co.removeKeyText'), 'remove_context_rule', { context_rule_id: rule },
      // The account is what counts; the service is told so that its list follows.
      passkeyId ? () => ({ method: 'DELETE', path: `/v1/companies/${company.id}/signers/${passkeyId}`, body: undefined }) : undefined),
  );

  
  return (
    <Section title={t('co.devices')}>
      {error && <p className="notice bad" role="alert">{error}</p>}
      {waiting.map((k) => (
        <div key={k.passkeyId} className="notice">
          <Icon name="key" />
          <span className="grow"><b><Name>{personOf(k.userId)?.name || personOf(k.userId)?.email}</Name></b> <small>{k.label}</small></span>
          <Button label={t('co.approve')} variant="primary" isDisabled={signs(k.userId) && !signing} onClick={() => approve(k)} />
        </div>
      ))}
      <Gate load={load}>
        {(rules) => (
          <>
            {rules.length === 1 && <p className="notice"><Icon name="alert" /> {t('co.secondKey')}</p>}
            <ul className="rows">
              {rules.map((r) => {
                const k = company.devices.find((x) => x.credentialId === r.credentialId);
                const mineHere = signing?.credentialIds.includes(r.credentialId);
                return (
                  <li key={r.rule} className="row wrap">
                    <span className="badge"><Icon name="key" /></span>
                    <span className="grow">
                      <b>{k && personOf(k.userId) ? <Name>{personOf(k.userId)!.name}</Name> : t('co.deviceOther')}</b>
                      <small>{k?.label ?? r.credentialId.slice(0, 10)}{mineHere && ` · ${t('co.deviceThis')}`}</small>
                    </span>
                    {signing && rules.length > 1 && <Button label={t('co.removeKey')} variant="ghost" onClick={() => remove(r.rule, k?.passkeyId)} />}
                  </li>
                );
              })}
            </ul>
          </>
        )}
      </Gate>
      {sheet && <SignSheet spec={sheet} onClose={(done) => (setSheet(undefined), done && changed())} />}
    </Section>
  );
}
