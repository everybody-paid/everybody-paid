/** A finished project on the test network, apart from the real ones and read only: no key, no button signs. */
import { readSnapshot } from '../chain/chain';
import { addressUrl, chainConfig } from '../chain/config';
import { t } from '../i18n';
import { useLoad } from '../state/load';
import { Chain } from '../ui/Chain';
import { Icon } from '../ui/Icon';
import { Gate, Head, Section } from '../ui/parts';
import { RecordList } from './Record';
import { sampleNames } from './sampleNames';

export function Sample() {
  const site = chainConfig().sampleSite;
  const load = useLoad(site ? `chain.${site}` : undefined, () => readSnapshot(site!));
  return (
    <>
      <Head title={t('sample.title')} sub={t('sample.text')} />
      {!site ? <p className="notice">{t('notFound')}</p> : (
        <Gate load={load}>
          {(s) => {
            const names = sampleNames(s);
            return (
              <>
                <Chain snapshot={s} names={names} extra={<a href={addressUrl(s.address)} target="_blank" rel="noreferrer">{t('testnet')} <Icon name="external" size={12} /></a>} />
                <Section title={t('rec.title')}><RecordList s={s} /></Section>
              </>
            );
          }}
        </Gate>
      )}
    </>
  );
}
