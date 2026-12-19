let uid = 0;

/** Kekenik mark: prompt chevron + cursor + spark, all in the aurora gradient. */
export function LogoMark({ size = 20, class: cls }: { size?: number; class?: string }) {
  const id = `kk-g${++uid}`;
  return (
    <svg class={cls} width={size} height={size} viewBox="0 0 32 32" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id={id} x1="4" y1="4" x2="28" y2="28" gradientUnits="userSpaceOnUse">
          <stop offset="0" stop-color="var(--accent)" />
          <stop offset="0.55" stop-color="var(--accent-2)" />
          <stop offset="1" stop-color="var(--accent-3)" />
        </linearGradient>
      </defs>
      <rect x="1.5" y="1.5" width="29" height="29" rx="9" fill="var(--bg-1)" stroke={`url(#${id})`} stroke-width="1.5" />
      <path d="M9.5 11.5 16 17l-6.5 5.5" stroke={`url(#${id})`} stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" />
      <path d="M17.5 22.5h5.5" stroke={`url(#${id})`} stroke-width="2.4" stroke-linecap="round" />
      <path d="M22.5 7.2l.9 2.4 2.4.9-2.4.9-.9 2.4-.9-2.4-2.4-.9 2.4-.9z" fill={`url(#${id})`} />
    </svg>
  );
}
