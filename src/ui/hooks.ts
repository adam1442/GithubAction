import { useEffect, useRef, useState } from 'preact/hooks';
import type { Store } from '../app/store';

/** Subscribe a component to a slice of a store. Selectors should return primitives or stable references. */
export function useStore<T extends object, S>(store: Store<T>, selector: (s: T) => S): S {
  const sel = useRef(selector);
  sel.current = selector;
  const [value, setValue] = useState(() => selector(store.get()));
  useEffect(() => {
    setValue(sel.current(store.get()));
    return store.subscribe((s) => setValue(sel.current(s)));
  }, [store]);
  return value;
}
