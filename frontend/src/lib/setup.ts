import type { Roll, RollDraft } from "../api/rolls";

/** The gear a person keeps using between rolls; remembered on this device. */
export interface Setup {
  camera_id: string;
  lens_ids: string[];
  format_id: string;
  developer_id: string;
}

const KEY = "darkroom.setup";

export function loadSetup(): Setup | null {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return null;
    const s = JSON.parse(raw);
    if (s && typeof s === "object") {
      return {
        camera_id: String(s.camera_id ?? ""),
        // Before #110 a single lens_id was saved.
        lens_ids: Array.isArray(s.lens_ids)
          ? s.lens_ids.map(String)
          : s.lens_id
            ? [String(s.lens_id)]
            : [],
        format_id: String(s.format_id ?? ""),
        developer_id: String(s.developer_id ?? ""),
      };
    }
  } catch {
    // unreadable or storage blocked: behave as if nothing was saved
  }
  return null;
}

export function saveSetup(s: Setup): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(s));
  } catch {
    // private mode etc.; remembering is a convenience only
  }
}

/**
 * When a camera is picked, take its lenses and format from its most recent roll.
 * A fixed-lens camera's last roll has no lenses, which clears them (N/A).
 * With no previous roll the draft is left alone.
 */
export function applyCameraDefaults(draft: Partial<RollDraft>, last: Roll | null): Partial<RollDraft> {
  if (!last) return draft;
  return { ...draft, lens_ids: last.lenses.map((l) => l.id), format_id: last.format.id };
}
