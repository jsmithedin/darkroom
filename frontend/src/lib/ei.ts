/**
 * The EI once better information arrives: one that was chosen stands, but an empty one, or one
 * only filled in from the film's box speed, gives way to `next`.
 */
export function keepChosenEi(ei: string, boxIso: number | null, next: number): string {
  return !ei || Number(ei) === boxIso ? String(next) : ei;
}

/** An exposure index as typed: up to five digits and two decimals, such as 400 or 12.5. */
export const EI_PATTERN = /^\d{1,5}(\.\d{1,2})?$/;
