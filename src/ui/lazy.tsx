import { h, type ComponentType, type VNode } from 'preact';
import { useEffect, useState } from 'preact/hooks';
import { toast } from './Toasts';

/** Skeleton shown only while a chunk is loading (delayed 160 ms in CSS so fast loads never flash it); removed on load. */
export const modalSkeleton = (): VNode => h('div', { class: 'skel-wrap', 'aria-hidden': 'true' }, h('div', { class: 'skel-card' }, h('i', { class: 'skel-bar is-title' }), h('i', { class: 'skel-bar' }), h('i', { class: 'skel-bar' }), h('i', { class: 'skel-bar is-short' })));

/** Minimal code-splitting helper (no preact/compat): renders the fallback until the chunk has loaded, then re-renders once. */
export function lazyComponent<P extends object>(load: () => Promise<ComponentType<P>>, fallback?: () => VNode): ComponentType<P> {
  let loaded: ComponentType<P> | null = null;
  let pending: Promise<void> | null = null;
  return function Lazy(props: P) {
    const [failed, setFailed] = useState(false);
    const [, bump] = useState(0);
    useEffect(() => {
      if (loaded) return;
      pending ??= load().then((c) => { loaded = c; }, () => { pending = null; throw new Error('chunk'); });
      pending.then(() => bump((n) => n + 1), () => { setFailed(true); toast('Could not load this panel — try again', 'danger', { once: 'chunk-fail' }); });
    }, []);
    if (loaded) return h(loaded as ComponentType<object>, props);
    return failed || !fallback ? null : fallback();
  };
}
