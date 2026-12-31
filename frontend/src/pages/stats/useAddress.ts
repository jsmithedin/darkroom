import { useSearchParams } from "react-router-dom";

/**
 * A choice kept in the address, so it survives a reload and the Back button. The first option is the
 * default: it is left out of the address, and stands in for anything not on the list.
 */
export function useAddress<T extends string>(key: string, options: readonly T[]): [T, (value: T) => void] {
  const [params, setParams] = useSearchParams();
  const value = options.find((o) => o === params.get(key)) ?? options[0];
  function set(next: T) {
    setParams(
      (current) => {
        const updated = new URLSearchParams(current);
        if (next === options[0]) updated.delete(key);
        else updated.set(key, next);
        return updated;
      },
      { replace: true },
    );
  }
  return [value, set];
}
