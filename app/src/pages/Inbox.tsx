/** Home: what waits for this company, until when, and what happens if nobody does anything. */
import { Button } from '@astryxdesign/core/Button';
import { inbox } from '../api';
import type { InboxItem } from '../api/types';
import { known, t } from '../i18n';
import { dateTime, money } from '../i18n/format';
import { useDrafts } from '../state/drafts';
import { useLoad, useNow } from '../state/load';
import { go, Link } from '../state/router';
import { type Company, useSession } from '../state/session';
import { Icon, type IconName } from '../ui/Icon';
import { Empty, Gate, Head } from '../ui/parts';

const ICONS: Record<string, IconName> = {
  invitation: 'mail', open_project: 'projects', send_contract: 'file', accept_contract: 'file', approve_lot: 'check', approve_device: 'key',
  remove_signer: 'key', certify: 'camera', answer_claim: 'alert', decide_claim: 'alert', decide_completion: 'alert', object_change: 'alert',
  agree_change: 'check', apply: 'file', include_share: 'file', pay_application: 'coin', send_released: 'coin', rejected: 'alert', defects_ending: 'clock', mail_bounced: 'mail', add_second_key: 'key',
};

export function linkOf(item: InboxItem): string {
  if (['approve_device', 'remove_signer', 'add_second_key'].includes(item.kind)) return '/company';
  if (!item.projectId || item.kind === 'invitation') return '/projects';
  if (item.lot && (item.kind === 'apply' || item.kind === 'include_share')) return `/projects/${item.projectId}/apply/${item.lot}`;
  if (item.lot && item.kind === 'pay_application') return `/projects/${item.projectId}/applications/${item.lot}`;
  return item.lot ? `/projects/${item.projectId}/lots/${item.lot}` : `/projects/${item.projectId}`;
}

function Item({ item, now }: { item: InboxItem; now: number }) {
  const title = known(`kind.${item.kind}`);
  const nothing = item.ifNothing && known(`if.${item.ifNothing.code}`);
  const soon = item.deadline !== undefined && item.deadline - now < 3 * 86_400;
  return (
    <li>
      <Link className="task" to={linkOf(item)}>
        <span className="badge"><Icon name={ICONS[item.kind] ?? 'inbox'} /></span>
        <span className="grow">
          <b>{title ? t(title) : item.kind}</b>
          {item.kind === 'invitation' && <small>{t('inbox.useLink')}</small>}
          {nothing && <small>{t('inbox.ifNothing')}: {t(nothing)}</small>}
          {item.deadline !== undefined && (
            <small className={soon ? 'due soon' : 'due'}><Icon name="clock" size={14} /> {t('inbox.until', { date: dateTime(item.deadline) })}</small>
          )}
        </span>
        {item.amount && <span className="end num">{money(BigInt(item.amount))}</span>}
        <Icon name="next" size={16} />
      </Link>
    </li>
  );
}

export function Inbox({ company }: { company: Company }) {
  const load = useLoad(`inbox.${company.id}`, () => inbox(company.id).then((page) => page.items), 20_000);
  const { signing } = useSession();
  const drafts = useDrafts();
  const now = useNow();
  return (
    <>
      <Head title={t('nav.inbox')} sub={<bdi>{company.name}</bdi>} />
      {!company.account && (
        <div className="notice">
          <Icon name="key" /> <span>{t('co.finish')}</span>
          <Button label={t('continue')} variant="primary" size="sm" onClick={() => go('/company/new')} />
        </div>
      )}
      {company.account && !signing && (
        <div className="notice">
          <Icon name="key" /> <span>{t('lot.notSigner')}</span>
          <Button label={t('device.add')} size="sm" onClick={() => go('/me')} />
        </div>
      )}
      {drafts.length > 0 && (
        <ul className="rows">
          {drafts.map((draft) => (
            <li key={draft.key}>
              <Link className="task draft" to={draft.path}>
                <span className="badge"><Icon name="offline" /></span>
                <span className="grow"><b>{draft.label}</b><small>{t('preparedHint')}</small></span>
                <Icon name="next" size={16} />
              </Link>
            </li>
          ))}
        </ul>
      )}
      <Gate load={load}>
        {(items) =>
          items.length === 0 ? (
            <Empty icon="check" title={t('inbox.empty')} text={t('inbox.emptyHint')}>
              <Button label={t('inbox.newProject')} variant="primary" size="lg" onClick={() => go('/projects/new')} />
            </Empty>
          ) : (
            <ul className="rows">{items.map((item) => <Item key={item.key} item={item} now={now} />)}</ul>
          )}
      </Gate>
    </>
  );
}
