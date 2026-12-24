/** What happens on the chain reaches every open screen: the service follows the network and tells us.
 *  Money for this company lands with a sound; every page that shows figures reads them again. */
import { useEffect, useSyncExternalStore } from 'react';
import type { LiveEvent } from '../api/types';

export const LIVE = 'hb:live';
const MONEY = ['paid', 'chain_paid', 'paid_early', 'released'];

const listeners = new Set<() => void>();
let arrival: LiveEvent | undefined;
const show = (next: LiveEvent | undefined) => {
  arrival = next;
  listeners.forEach((run) => run());
};
export const dismissArrival = () => show(undefined);
export const useArrival = () =>
  useSyncExternalStore((run) => (listeners.add(run), () => void listeners.delete(run)), () => arrival);

let sound: AudioContext | undefined;
// A browser lets a page play only after somebody has touched it.
addEventListener('pointerdown', () => (sound ??= new AudioContext()), { once: true });

/** Two soft rising notes. */
export function chime(): void {
  navigator.vibrate?.([30, 60, 30]);
  if (!sound) return;
  void sound.resume();
  [659.25, 987.77].forEach((pitch, i) => {
    const at = sound!.currentTime + i * 0.11;
    const tone = sound!.createOscillator();
    const volume = sound!.createGain();
    tone.frequency.value = pitch;
    volume.gain.setValueAtTime(0, at);
    volume.gain.linearRampToValueAtTime(0.12, at + 0.015);
    volume.gain.exponentialRampToValueAtTime(0.0001, at + 0.7);
    tone.connect(volume).connect(sound!.destination);
    tone.start(at);
    tone.stop(at + 0.75);
  });
}

/** Listens while somebody is signed in. The browser reconnects by itself and says where it stopped. */
export function useLive(signedIn: boolean): void {
  useEffect(() => {
    if (!signedIn || !('EventSource' in window)) return;
    const stream = new EventSource('/v1/live', { withCredentials: true });
    stream.onmessage = (message) => {
      let event: LiveEvent;
      try {
        event = JSON.parse(message.data as string) as LiveEvent;
      } catch {
        return;
      }
      dispatchEvent(new CustomEvent(LIVE, { detail: event }));
      if (MONEY.includes(event.kind) && event.role === 'paid' && event.amount && BigInt(event.amount) > 0n) {
        show(event);
        chime();
      }
    };
    return () => stream.close();
  }, [signedIn]);
}
