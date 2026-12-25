/** The sample's companies are ours, so they have names. No other site's proof page ever names anybody. */
import type { Snapshot } from '../chain/types';
import { t } from '../i18n';

export function sampleNames(s: Snapshot): Record<string, string> {
  const names: Record<string, string> = { [s.client]: t('front.client') };
  for (const lot of s.lots) names[lot.terms.payee] = lot.parent == null ? t('front.main') : lot.id === 2 ? t('front.sub1') : t('front.sub2');
  return names;
}
