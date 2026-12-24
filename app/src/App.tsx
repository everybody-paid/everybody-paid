/** Routes. Signed-in pages and everything that needs the Stellar SDK load when first opened. */
import { Button } from '@astryxdesign/core/Button';
import { type ComponentType, lazy, type ReactNode, Suspense, useEffect, useRef } from 'react';
import { t, useLanguage } from './i18n';
import { Front } from './pages/Front';
import { useDrafts } from './state/drafts';
import { useLive } from './state/live';
import { useOnline } from './state/load';
import { go, Link, usePath } from './state/router';
import { type Company, useSession } from './state/session';
import { Arrival } from './ui/Arrival';
import { Icon, type IconName } from './ui/Icon';
import { Loading } from './ui/parts';

const named = <M, K extends keyof M>(load: () => Promise<M>, name: K) =>
  lazy(async () => ({ default: (await load())[name] as ComponentType<any> })); // eslint-disable-line @typescript-eslint/no-explicit-any

const SignIn = named(() => import('./pages/SignIn'), 'SignIn');
const CompanyNew = named(() => import('./pages/CompanyNew'), 'CompanyNew');
const Device = named(() => import('./pages/ThisDevice'), 'DevicePage');
const Join = named(() => import('./pages/Join'), 'Join');
const Inbox = named(() => import('./pages/Inbox'), 'Inbox');
const Projects = named(() => import('./pages/Projects'), 'Projects');
const ProjectNew = named(() => import('./pages/Projects'), 'ProjectNew');
const ProjectPage = named(() => import('./pages/Project'), 'ProjectPage');
const Offer = named(() => import('./pages/Offer'), 'Offer');
const Contract = named(() => import('./pages/Contract'), 'Contract');
const RecordPage = named(() => import('./pages/Record'), 'RecordPage');
const CompanyPage = named(() => import('./pages/Company'), 'CompanyPage');
const MePage = named(() => import('./pages/Me'), 'MePage');
const Sample = named(() => import('./pages/Sample'), 'Sample');
const Check = named(() => import('./pages/Check'), 'Check');
const Apply = named(() => import('./pages/Apply'), 'Apply');
const Pay = named(() => import('./pages/Pay'), 'Pay');
const Money = named(() => import('./pages/Money'), 'Money');
const Proof = named(() => import('./pages/Proof'), 'Proof');
const Status = named(() => import('./pages/Info'), 'Status');
const Legal = named(() => import('./pages/Info'), 'Legal');

function route(path: string, company: Company | undefined): { view: ReactNode; signedIn: boolean } {
  const [, a, b, c, d] = path.split('/');
  const open = (view: ReactNode) => ({ view, signedIn: false });
  const own = (view: (mine: Company) => ReactNode) => ({ view: company ? view(company) : <CompanyNew />, signedIn: true });
  if (a === 'sign-in' || a === 'welcome') return open(a === 'welcome' ? <Front /> : <SignIn />);
  if (a === 'join' && b) return open(<Join token={b} />);
  if (a === 'sample') return open(<Sample />);
  if (a === 'proof' && b && c) return open(<Proof key={path} site={b} seq={Number(c)} />);
  if (a === 'check') return open(<Check />);
  if (a === 'status') return open(<Status />);
  if (a === 'terms' || a === 'privacy') return open(<Legal page={a} />);
  if (!a) return own((mine) => <Inbox key={mine.id} company={mine} />);
  if (a === 'company') return b === 'new' ? { view: <CompanyNew />, signedIn: true } : own((mine) => <CompanyPage key={mine.id} mine={mine} />);
  if (a === 'money') return own((mine) => <Money key={mine.id} company={mine} />);
  if (a === 'me') return { view: <MePage />, signedIn: true };
  if (a === 'projects') {
    if (!b) return own(() => <Projects />);
    if (b === 'new') return own((mine) => <ProjectNew company={mine} />);
    if (c === 'offer') return own(() => <Offer key={path} id={b} draftId={d} />);
    if (c === 'record') return own(() => <RecordPage id={b} />);
    if (c === 'apply' && d) return own(() => <Apply key={path} id={b} lotId={Number(d)} />);
    if (c === 'applications' && d) return own(() => <Pay key={path} id={b} lotId={Number(d)} />);
    if ((c === 'lots' || c === 'pay') && d) return own(() => <Contract key={`${b}${d}`} id={b} lotId={Number(d)} payNow={c === 'pay'} />);
    if (!c) return own(() => <ProjectPage key={b} id={b} />);
  }
  return open(<p className="notice">{t('notFound')}</p>);
}

export function App() {
  useLanguage();
  const path = usePath();
  const online = useOnline();
  const drafts = useDrafts();
  const { me, company } = useSession();
  const main = useRef<HTMLElement>(null);
  const first = useRef(true);

  useLive(!!me);

  useEffect(() => {
    // After a change of page the heading gets the focus, so that screen readers announce where we are.
    if (first.current) return void (first.current = false);
    const timer = setTimeout(() => (main.current?.querySelector('h1') ?? main.current)?.focus({ preventScroll: true }), 60);
    return () => clearTimeout(timer);
  }, [path]);

  // Signed in by mail code on a further device: the companies show once a signer has approved its passkey.
  const locked = !!me && me.companies.length === 0 && me.passkeys.length > 0;
  const routed = route(path, company);
  const found = locked && routed.signedIn && path !== '/me' ? { view: <Device />, signedIn: true } : routed;
  // Signed out on a page of one's own: the front page at the root, else the way in.
  const view = found.signedIn && me === null ? (path === '/' ? <Front /> : <SignIn />) : found.signedIn && !me ? <Loading /> : found.view;
  const tabs: [string, IconName, string][] = [
    ['/', 'inbox', t('nav.inbox')], ['/projects', 'projects', t('nav.projects')], ['/money', 'coin', t('nav.money')], ['/company', 'company', t('nav.company')], ['/me', 'settings', t('nav.me')],
  ];

  return (
    <div className={me ? 'app signed' : path === '/' || path === '/welcome' ? 'app poster' : 'app'}>
      <a className="skip" href="#main">{t('skip')}</a>
      <header className="top">
        <Link to="/" className="brand"><img src={!me && (path === '/' || path === '/welcome') ? '/icon-ink.svg' : '/icon.svg'} alt="" width={28} height={28} /> {t('brand')}</Link>
        {me && (
          <nav aria-label={t('brand')} className="tabs">
            {tabs.map(([to, icon, label]) => (
              <Link key={to} to={to} aria-current={(to === '/' ? path === '/' : path.startsWith(to)) ? 'page' : undefined}>
                <Icon name={icon} /> <span>{label}</span>
              </Link>
            ))}
          </nav>
        )}
        <span className="testtag" title={t('testnetHint')}>{t('testnet')}</span>
        {!me && path !== '/sign-in' && !path.startsWith('/join/') && <Button label={t('nav.signIn')} variant="ghost" onClick={() => go('/sign-in')} />}
      </header>
      {!online && <p className="banner" role="status"><Icon name="offline" size={16} /> {t('offline')}{drafts.length > 0 && ` ${t('prepared', { n: drafts.length })}`}</p>}
      <main id="main" ref={main} tabIndex={-1}>
        <Suspense fallback={<Loading />}>{view}</Suspense>
      </main>
      <Arrival />
      <footer>
        {([['/sample', 'nav.sample'], ['/check', 'nav.check'], ['/status', 'nav.status'], ['/terms', 'nav.terms'], ['/privacy', 'nav.privacy']] as const).map(([to, key]) => (
          <Link key={to} to={to}>{t(key)}</Link>
        ))}
      </footer>
    </div>
  );
}
