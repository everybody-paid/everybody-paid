/** Money has just arrived for this company: on a phone the whole screen says so, in the colour of the cover. */
import { useEffect } from 'react';
import { t } from '../i18n';
import { money } from '../i18n/format';
import { dismissArrival, useArrival } from '../state/live';
import { Link } from '../state/router';

export function Arrival() {
  const event = useArrival();
  const open = !!event?.amount;

  useEffect(() => {
    if (!open) return;
    const close = (key: KeyboardEvent) => key.key === 'Escape' && dismissArrival();
    addEventListener('keydown', close);
    return () => removeEventListener('keydown', close);
  }, [open]);

  if (!event?.amount) return null;
  return (
    <div className="arrival-back" key={`${event.lot}-${event.seq}`}>
      <div className="arrival" role="alertdialog" aria-labelledby="arrived-amount">
        <i className="bigsign" aria-hidden="true" />
        <p className="arrival-word">{t('arrive.paid')}</p>
        <strong id="arrived-amount" className="num">+{money(BigInt(event.amount))}</strong>
        <p>{t('arrive.where')} · {t('testnet')}</p>
        <Link to="/money" className="arrival-see" onClick={dismissArrival}>{t('arrive.see')}</Link>
        <button type="button" className="arrival-close" onClick={dismissArrival}>{t('close')}</button>
      </div>
    </div>
  );
}
