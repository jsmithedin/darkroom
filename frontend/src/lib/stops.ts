/** Mirrors the backend: stops of over (+) or under (-) exposure relative to box speed. */
export function stopsVsBox(ei: number, boxIso: number): number | null {
  if (!(ei > 0) || !(boxIso > 0)) return null;
  const raw = Math.log2(ei / boxIso);
  const rounded = Math.sign(raw) * Math.round(Math.abs(raw) * 10) / 10; // halves away from zero
  return rounded === 0 ? 0 : rounded;
}

/** What those stops mean for the roll: "Pushed 2 stops", "Pulled 1 stop", "At box speed". */
export function pushPull(stops: number): string {
  if (stops === 0) return "At box speed";
  const size = Math.abs(stops);
  return `${stops > 0 ? "Pushed" : "Pulled"} ${size} ${size === 1 ? "stop" : "stops"}`;
}
