import { Button } from '@astryxdesign/core/Button';
import { TextInput } from '@astryxdesign/core/TextInput';
import { type FormEvent, useState } from 'react';
import { projects } from '../api';
import { sentenceOf } from '../api/http';
import { t } from '../i18n';
import { useLoad } from '../state/load';
import { go } from '../state/router';
import type { Company } from '../state/session';
import { Empty, Gate, Head, Name, RowLink } from '../ui/parts';

export function Projects() {
  const load = useLoad('projects', () => projects.list().then((page) => page.items));
  return (
    <>
      <Head title={t('pj.title')}>
        <Button label={t('pj.new')} variant="primary" onClick={() => go('/projects/new')} />
      </Head>
      <Gate load={load}>
        {(items) =>
          items.length === 0 ? (
            <Empty icon="projects" title={t('pj.empty')} text={t('pj.emptyHint')} />
          ) : (
            <ul className="rows">
              {items.map((p) => (
                <RowLink key={p.id} to={`/projects/${p.id}`} icon="projects" title={<Name>{p.name}</Name>} sub={t(p.state === 'open' ? 'pj.open' : 'pj.draft')} />
              ))}
            </ul>
          )}
      </Gate>
    </>
  );
}

export function ProjectNew({ company }: { company: Company }) {
  const [name, setName] = useState(() => sessionStorage.getItem('holdback.projectName') ?? '');
  const [address, setAddress] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!name.trim()) return setError(t('err.required'));
    setBusy(true);
    setError('');
    try {
      const made = await projects.create(company.id, name.trim());
      if (address.trim()) await projects.update(made.id, { version: made.version, siteAddress: address.trim() });
      sessionStorage.removeItem('holdback.projectName');
      go(`/projects/${made.id}`, true);
    } catch (e) {
      setError(sentenceOf(e));
      setBusy(false);
    }
  };

  return (
    <div className="narrow">
      <Head title={t('pj.new')} back="/projects" backLabel={t('nav.projects')} sub={t('pj.step', { n: 1 })} />
      <form className="card stack" onSubmit={submit} noValidate>
        <TextInput label={t('pj.name')} description={t('pj.publicHint')} size="lg" value={name}
          onChange={(v) => (setName(v), sessionStorage.setItem('holdback.projectName', v))} />
        <TextInput label={t('pj.address')} size="lg" isOptional value={address} onChange={setAddress} />
        {error && <p className="notice bad" role="alert">{error}</p>}
        <Button type="submit" label={t('continue')} variant="primary" size="lg" isLoading={busy} />
      </form>
    </div>
  );
}
