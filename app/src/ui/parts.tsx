import { Button } from '@astryxdesign/core/Button';
import { Spinner } from '@astryxdesign/core/Spinner';
import { type ReactNode, type SelectHTMLAttributes, useId } from 'react';
import { say } from '../chain/errors';
import { t } from '../i18n';
import { dateTime } from '../i18n/format';
import { go, Link } from '../state/router';
import { Icon, type IconName } from './Icon';

/** A name or note typed by somebody: its own direction, and it may wrap anywhere. */
export const Name = ({ children }: { children: ReactNode }) => (
  <bdi className="name" dir="auto" title={typeof children === 'string' ? children : undefined}>{children}</bdi>
);

export const Loading = () => (
  <div className="skeleton" role="status">
    <span className="sr">{t('loading')}</span>
    <i /><i /><i />
  </div>
);

export const Waiting = ({ text }: { text: string }) => (
  <p className="waiting" role="status"><Spinner size="sm" /> {text}</p>
);

export function Failure({ error, retry }: { error: unknown; retry?: () => void }) {
  return (
    <div className="notice bad" role="alert">
      <Icon name="alert" />
      <span>{say(error)}</span>
      {retry && <Button label={t('retry')} size="sm" onClick={() => void retry()} />}
    </div>
  );
}

/** Loading, failure with nothing to show, or the content with the age of old figures. */
export function Gate<T>({ load, children }: { load: { data?: T; at?: number; error?: unknown; reload: () => void }; children: (data: T) => ReactNode }) {
  if (load.data === undefined) return load.error ? <Failure error={load.error} retry={load.reload} /> : <Loading />;
  return (
    <>
      {load.error !== undefined && (
        <p className="stale" role="status">
          <Icon name="offline" size={16} /> {say(load.error)} {load.at && t('asOf', { when: dateTime(load.at / 1000) })}
        </p>
      )}
      {children(load.data)}
    </>
  );
}

export const Empty = ({ icon, title, text, children }: { icon: IconName; title: string; text?: string; children?: ReactNode }) => (
  <div className="empty">
    <span className="badge"><Icon name={icon} size={26} /></span>
    <h2>{title}</h2>
    {text && <p>{text}</p>}
    {children}
  </div>
);

export const Head = ({ title, back, backLabel, sub, children }: { title: ReactNode; back?: string; backLabel?: string; sub?: ReactNode; children?: ReactNode }) => (
  <header className="head">
    {back && (
      <Link to={back} className="backlink">
        <Icon name="back" size={16} /> <Name>{backLabel ?? t('back')}</Name>
      </Link>
    )}
    <div>
      <h1 tabIndex={-1} dir="auto">{title}</h1>
      {sub && <p className="muted">{sub}</p>}
    </div>
    {children && <div className="actions">{children}</div>}
  </header>
);

export const Section = ({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) => (
  <section className="section">
    <div className="sectionhead">
      <h2>{title}</h2>
      {action}
    </div>
    {children}
  </section>
);

export function Select({ label, options, ...rest }: { label: string; options: [string, string][] } & SelectHTMLAttributes<HTMLSelectElement>) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <select id={id} {...rest}>
        {options.map(([value, text]) => <option key={value} value={value}>{text}</option>)}
      </select>
    </div>
  );
}

export const Terms = ({ rows }: { rows: [string, ReactNode][] }) => (
  <dl className="terms">
    {rows.map(([label, value]) => (
      <div key={label}>
        <dt>{label}</dt>
        <dd>{value}</dd>
      </div>
    ))}
  </dl>
);

export const RowLink = ({ to, icon, title, sub, end }: { to: string; icon?: IconName; title: ReactNode; sub?: ReactNode; end?: ReactNode }) => (
  <li>
    <a className="row" href={to} onClick={(e) => { if (!e.metaKey && !e.ctrlKey && e.button === 0) { e.preventDefault(); go(to); } }}>
      {icon && <span className="badge"><Icon name={icon} /></span>}
      <span className="grow">
        <b>{title}</b>
        {sub && <small>{sub}</small>}
      </span>
      {end && <span className="end">{end}</span>}
      <Icon name="next" size={16} />
    </a>
  </li>
);
