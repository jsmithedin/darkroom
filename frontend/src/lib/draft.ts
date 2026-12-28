import type { RollDraft } from "../api/rolls";

/** The unsaved new roll, kept on this device so a reload or sign-in redirect does not lose it. */
export interface StoredDraft {
  draft: RollDraft;
  boxIso: number | null;
}

const KEY = "darkroom.draft";

/** Setup fields alone are already remembered; only typed or roll-specific values are worth keeping. */
export function hasContent(d: RollDraft): boolean {
  return [d.film_id, d.ei, d.dev_time_min, d.filter_id, d.subject, d.notes].some(Boolean);
}

/** The saved draft laid over `blank`; anything of the wrong type is ignored. */
export function loadDraft(blank: RollDraft): StoredDraft | null {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) ?? "null");
    if (!s?.draft) return null;
    const draft = { ...blank } as Record<string, unknown>;
    for (const [key, fallback] of Object.entries(blank)) {
      const value = s.draft[key];
      const sameType = Array.isArray(fallback)
        ? Array.isArray(value) && value.every((v) => typeof v === "string")
        : typeof value === typeof fallback;
      if (sameType) draft[key] = value;
    }
    return { draft: draft as unknown as RollDraft, boxIso: Number(s.boxIso) || null };
  } catch {
    return null; // unreadable or storage blocked
  }
}

/** Whether an unsaved new roll is being kept. */
export function hasDraft(): boolean {
  try {
    return localStorage.getItem(KEY) !== null;
  } catch {
    return false;
  }
}

export function saveDraft(stored: StoredDraft): void {
  if (!hasContent(stored.draft)) return clearDraft();
  try {
    localStorage.setItem(KEY, JSON.stringify(stored));
  } catch {
    // private mode etc.; keeping the draft is a convenience only
  }
}

export function clearDraft(): void {
  try {
    localStorage.removeItem(KEY);
  } catch {
    // as above
  }
}
