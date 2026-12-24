const paths = {
  split: 'M12 3v7M12 10c0 4-6 3-6 9M12 10c0 4 6 3 6 9M12 10v9M6 21h.01M12 21h.01M18 21h.01',
  lock: 'M7 11V8a5 5 0 0 1 10 0v3M6 11h12v9H6z',
  inbox: 'M4 13l2.5-8h11L20 13v6H4zM4 13h5a3 3 0 0 0 6 0h5',
  projects: 'M4 20V5h10v15M14 9h6v11M3 20h18M7 8h4M7 12h4M7 16h4',
  company: 'M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM3 20c0-3.300 2.7-6 6-6s6 2.700 6 6M16 4.5a3.5 3.500 0 0 1 0 6.500M17 14c2.400.7 4 3 4 6',
  settings: 'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19.4 13a7.6 7.6 0 0 0 0-2l2-1.5-2-3.5-2.4 1a7.6 7.6 0 0 0-1.700-1L15 3.500h-4L10.700 6a7.600 7.600 0 0 0-1.700 1l-2.400-1-2 3.500 2 1.500a7.600 7.600 0 0 0 0 2l-2 1.500 2 3.500 2.400-1a7.600 7.600 0 0 0 1.700 1l.3 2.500h4l.3-2.500a7.600 7.600 0 0 0 1.700-1l2.400 1 2-3.500z',
  check: 'M5 12.500l4.500 4.500L19 7.500',
  external: 'M14 5h5v5M19 5l-8 8M17 14v5H5V7h5',
  clock: 'M12 7v5l3 2M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z',
  offline: 'M3 3l18 18M8.500 16.500a5 5 0 0 1 7 0M5 13a10 10 0 0 1 5-2.700M19 13a10 10 0 0 0-3-2M2 9.500A15 15 0 0 1 6 7M22 9.500A15 15 0 0 0 11 5.100M12 20h.01',
  back: 'M15 5l-7 7 7 7',
  next: 'M9 5l7 7-7 7',
  download: 'M12 4v11M7 11l5 5 5-5M5 20h14',
  key: 'M12 11v4a6 6 0 0 1-1 3M8 17a9 9 0 0 0 1-4v-2a3 3 0 0 1 6 0v3M5.500 15c.4-1 .5-2 .5-3a6 6 0 0 1 12 0c0 3-.3 5-1 7M4 8a9 9 0 0 1 16 0',
  plus: 'M12 5v14M5 12h14',
  file: 'M7 3h7l4 4v14H7zM14 3v4h4M10 13h5M10 17h5',
  camera: 'M4 8h3l2-3h6l2 3h3v11H4zM12 16.500a3.500 3.500 0 1 0 0-7 3.500 3.500 0 0 0 0 7z',
  alert: 'M12 4l9 16H3zM12 10v5M12 17.500h.01',
  mail: 'M4 6h16v12H4zM4 7l8 6 8-6',
  coin: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM15 9.500c-.5-1-1.6-1.500-3-1.500-1.700 0-3 .8-3 2s1.300 1.700 3 2 3 .8 3 2-1.300 2-3 2c-1.400 0-2.500-.5-3-1.500M12 6.500v11',
  globe: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c2.500 2.500 3.500 5.500 3.500 9s-1 6.500-3.500 9c-2.500-2.500-3.500-5.500-3.500-9s1-6.500 3.500-9z',
} as const;

export type IconName = keyof typeof paths;

export function Icon({ name, size = 20 }: { name: IconName; size?: number }) {
  // Arrows point the other way where the text runs from right to left.
  return (
    <svg className={name === 'back' || name === 'next' ? 'icon flips' : 'icon'} width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false">
      <path d={paths[name]} />
    </svg>
  );
}
