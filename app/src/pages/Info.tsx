/** Status, terms and privacy. */
import { chainRoutes } from '../api';
import { t } from '../i18n';
import { dateTime } from '../i18n/format';
import { useLoad } from '../state/load';
import { Icon } from '../ui/Icon';
import { Gate, Head, Terms } from '../ui/parts';

const Mark = ({ ok, text }: { ok: boolean; text?: string }) => (
  <span className={ok ? 'good' : 'bad'}><Icon name={ok ? 'check' : 'alert'} size={16} /> {text}</span>
);

export function Status() {
  const load = useLoad('status', chainRoutes.status, 15_000);
  const when = (at: number | null) => (at ? dateTime(at) : t('status.never'));
  return (
    <div className="narrow">
      <Head title={t('status.title')} />
      <Gate load={load}>
        {(s) => (
          <>
            <p className={s.ok ? 'notice good' : 'notice bad'} role="status">{t(s.ok ? 'status.ok' : 'status.bad')} <span className="muted">{t('asOf', { when: dateTime(s.asOf) })}</span></p>
            <div className="card">
              <Terms rows={[
                [t('status.network'), <Mark key="n" ok={s.network.ok} text={`${s.network.ledgerAgeSeconds} s`} />],
                [t('status.follower'), <Mark key="f" ok={s.follower.lag < 60} text={String(s.follower.lag)} />],
                [t('status.mail'), <Mark key="m" ok={s.mail.failed === 0} text={`${s.mail.waiting} / ${s.mail.failed}`} />],
                [t('status.sponsor'), <Mark key="s" ok={s.sponsor.ok} />],
                [t('status.backup'), when(s.backup.lastAt)],
                [t('status.restore'), when(s.backup.restoreTestedAt)],
              ]} />
            </div>
          </>
        )}
      </Gate>
    </div>
  );
}

export function Legal({ page }: { page: 'terms' | 'privacy' }) {
  return (
    <article className="narrow prose">
      <h1 tabIndex={-1}>{t(`${page}.title`)}</h1>
      <p className="muted small">{t('legal.updated')}</p>
      {t(`${page}.body`).split('\n').map((paragraph) => <p key={paragraph}>{paragraph}</p>)}
    </article>
  );
}
