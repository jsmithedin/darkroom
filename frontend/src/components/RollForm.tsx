import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { useRefItems } from "../api/reference";
import { useStock } from "../api/stock";
import { useDevTimes } from "../api/devtimes";
import {
  type Roll,
  type RollDraft,
  fetchLastRoll,
  rollToDraft,
  useCreateRoll,
  useDeleteRoll,
  useUpdateRoll,
} from "../api/rolls";
import { hasContent, loadDraft, saveDraft } from "../lib/draft";
import { pushPull, stopsVsBox } from "../lib/stops";
import { applyCameraDefaults, loadSetup, saveSetup } from "../lib/setup";
import { FilmBox } from "../filmboxes/FilmBox";
import { ErrorNote } from "./ErrorNote";
import { RefSelect } from "./RefSelect";

const EI_PATTERN = /^\d{1,5}(\.\d{1,2})?$/;
const TIME_PATTERN = /^\d{1,3}(\.\d{1,2})?$/;

export function todayLocal(): string {
  const d = new Date();
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  return `${d.getFullYear()}-${mm}-${dd}`;
}

function emptyDraft(): RollDraft {
  const setup = loadSetup();
  return {
    dev_date: todayLocal(),
    camera_id: setup?.camera_id ?? "",
    lens_ids: setup?.lens_ids ?? [],
    format_id: setup?.format_id ?? "",
    film_id: "",
    ei: "",
    developer_id: setup?.developer_id ?? "",
    dev_time_min: "",
    filter_id: "",
    subject: "",
    notes: "",
    source: "factory",
    counts_against_stock: true,
  };
}

/** After saving a new roll: keep the setup (and date), clear everything specific to that roll. */
function afterSave(d: RollDraft): RollDraft {
  return {
    ...emptyDraft(),
    dev_date: d.dev_date,
    camera_id: d.camera_id,
    lens_ids: d.lens_ids,
    format_id: d.format_id,
    developer_id: d.developer_id,
    source: d.source,
  };
}

const MAX_LENSES = 10;

/** One lens select per lens used; more can be added when the lens was changed mid-roll. */
function LensPicker({ value, onChange }: { value: string[]; onChange: (ids: string[]) => void }) {
  const rows = value.length ? value : [""];
  return (
    <div className="stack lenses">
      {rows.map((id, i) => (
        <div className="row" key={i}>
          <RefSelect
            kind="lenses"
            label={i === 0 ? "Lens" : `Lens ${i + 1}`}
            value={id}
            onChange={(picked) => onChange(rows.map((x, j) => (j === i ? picked : x)))}
            emptyLabel={i === 0 ? "N/A" : "Choose…"}
          />
          {i > 0 && (
            <button
              type="button"
              className="button"
              aria-label={`Remove lens ${i + 1}`}
              onClick={() => onChange(rows.filter((_, j) => j !== i))}
            >
              Remove
            </button>
          )}
        </div>
      ))}
      {rows[0] && rows.length < MAX_LENSES && (
        <button type="button" className="button" onClick={() => onChange([...rows, ""])}>
          Add another lens
        </button>
      )}
    </div>
  );
}

/** The last logged and reference times for this film, EI and developer; tap one to use it. */
function TimeSuggestions({
  film,
  ei,
  developer,
  rollId,
  onPick,
}: {
  film: string;
  ei: string;
  developer: string;
  /** The roll being edited, whose own time is not a suggestion. */
  rollId?: string;
  onPick: (minutes: string) => void;
}) {
  const ready = Boolean(film && developer && EI_PATTERN.test(ei) && Number(ei) > 0);
  const times = useDevTimes({ film, developer, ei }, { enabled: ready });
  const group = ready ? times.data?.[0] : undefined;
  const last = group?.entries.find((e) => e.roll_id !== rollId);
  const options = [
    { label: "Last time", minutes: last?.minutes },
    { label: "Reference", minutes: group?.reference?.minutes },
  ].filter((o) => o.minutes !== undefined);
  if (!options.length) return null;
  return (
    <div className="row">
      {options.map((o) => (
        <button key={o.label} type="button" className="button" onClick={() => onPick(String(o.minutes))}>
          {o.label}: {o.minutes} min
        </button>
      ))}
    </div>
  );
}

interface Props {
  /** Present when editing an existing roll. */
  roll?: Roll;
  onDone?: () => void;
}

export function RollForm({ roll, onDone }: Props) {
  const editing = roll !== undefined;
  const qc = useQueryClient();
  const [restored] = useState(() => (roll ? null : loadDraft(emptyDraft())));
  const [draft, setDraft] = useState<RollDraft>(() =>
    roll ? rollToDraft(roll) : (restored?.draft ?? emptyDraft()),
  );
  const [boxIso, setBoxIso] = useState<number | null>(
    roll ? roll.film.box_iso : (restored?.boxIso ?? null),
  );
  const [saved, setSaved] = useState(false);
  const [localError, setLocalError] = useState("");
  const create = useCreateRoll();
  const update = useUpdateRoll(roll?.id ?? "");
  const remove = useDeleteRoll();
  const mutation = editing ? update : create;

  useEffect(() => {
    if (!editing) saveDraft({ draft, boxIso });
  }, [editing, draft, boxIso]);

  function clearForm() {
    if (!window.confirm("Clear this entry?")) return;
    setDraft(emptyDraft()); // the effect above then removes the stored draft
    setBoxIso(null);
    setLocalError("");
    create.reset();
  }

  function set<K extends keyof RollDraft>(key: K, value: RollDraft[K]) {
    setSaved(false);
    setDraft((d) => ({ ...d, [key]: value }));
  }

  async function pickCamera(id: string) {
    set("camera_id", id);
    if (editing || !id) return;
    const last = await qc.fetchQuery({
      queryKey: ["rolls", "last", id],
      queryFn: () => fetchLastRoll(id),
      staleTime: 0,
    });
    // only apply if the camera is still the chosen one when the answer arrives
    setDraft((d) => (d.camera_id === id ? ({ ...d, ...applyCameraDefaults(d, last) } as RollDraft) : d));
  }

  function pickFilm(id: string, item?: { box_iso?: number }) {
    set("film_id", id);
    const box = item?.box_iso ?? null;
    setBoxIso(box);
    if (box) set("ei", String(box)); // EI starts at the box speed
  }

  const stock = useStock(false);
  const films = useRefItems("films", { includeArchived: true });
  const formats = useRefItems("formats", { includeArchived: true });
  const developers = useRefItems("developers", { includeArchived: true });
  // film id -> rolls in stock, for the chosen format
  const counts =
    stock.data && draft.format_id
      ? new Map(
          stock.data
            .filter((r) => r.format.id === draft.format_id && r.rolls > 0)
            .map((r) => [r.film.id, r.rolls]),
        )
      : undefined;
  const film = films.data?.find((f) => f.id === draft.film_id);
  const format = formats.data?.find((f) => f.id === draft.format_id);
  // Only for new rolls: an existing one has already taken its roll from stock.
  const outOfStock =
    !editing && draft.counts_against_stock && counts && film && format && !counts.has(film.id);

  const eiNumber = EI_PATTERN.test(draft.ei) ? Number(draft.ei) : NaN;
  const stops = boxIso && eiNumber > 0 ? stopsVsBox(eiNumber, boxIso) : null;

  function submit(e: FormEvent) {
    e.preventDefault();
    setLocalError("");
    if (!(eiNumber > 0)) return setLocalError("EI must be a positive number, such as 400 or 12.5.");
    if (draft.dev_time_min && !TIME_PATTERN.test(draft.dev_time_min)) {
      return setLocalError("Development time must be a number of minutes, such as 9.5.");
    }
    mutation.mutate(draft, {
      onSuccess: () => {
        if (editing) return onDone?.();
        saveSetup({
          camera_id: draft.camera_id,
          lens_ids: [...new Set(draft.lens_ids.filter(Boolean))],
          format_id: draft.format_id,
          developer_id: draft.developer_id,
        });
        setDraft(afterSave(draft));
        setBoxIso(null);
        setSaved(true);
        onDone?.();
      },
    });
  }


  const developer = developers.data?.find((d) => d.id === draft.developer_id);

  return (
    <form onSubmit={submit} className="stack roll-form" aria-label={editing ? "Edit roll" : "Log a roll"}>
      {/* The roll as it will be written on the sleeve. */}
      <div className="roll-label">
        {film ? <FilmBox film={film} format={format?.name} /> : <div className="blank-box" aria-hidden="true" />}
        <div>
          {!film && <p className="muted">Choose the film to start.</p>}
          {eiNumber > 0 && <span className="ei">EI {draft.ei}</span>}
          {stops !== null && boxIso !== null && (
            <p className="stops" aria-live="polite">
              {pushPull(stops)} <span className="small">(box ISO {boxIso})</span>
            </p>
          )}
          {film && developer && (
            <p className="small">
              {developer.name}
              {TIME_PATTERN.test(draft.dev_time_min) && `, ${draft.dev_time_min} min`}
            </p>
          )}
        </div>
      </div>

      <RefSelect
        kind="films"
        label="Film"
        value={draft.film_id}
        onChange={pickFilm}
        required
        counts={counts}
      />
      {outOfStock && (
        <p className="small" role="status">
          No {film.name} {format.name} in stock.{" "}
          <Link to={`/purchases?film=${film.id}&format=${format.id}`}>Record a purchase</Link>, or
          untick “Counts against stock” for an old roll.
        </p>
      )}
      <label className="half">
        EI
        <input
          inputMode="decimal"
          value={draft.ei}
          onChange={(e) => set("ei", e.target.value)}
          placeholder="400 or 12.5"
          required
        />
      </label>
      <div className="half">
        <RefSelect
          kind="formats"
          label="Format"
          value={draft.format_id}
          onChange={(id) => set("format_id", id)}
          required
        />
      </div>
      <RefSelect kind="cameras" label="Camera" value={draft.camera_id} onChange={pickCamera} required />
      <LensPicker value={draft.lens_ids} onChange={(ids) => set("lens_ids", ids)} />

      <div className="half">
        <RefSelect
          kind="developers"
          label="Developer"
          value={draft.developer_id}
          onChange={(id) => set("developer_id", id)}
          required
        />
      </div>
      <label className="half">
        Development time (min)
        <input
          inputMode="decimal"
          value={draft.dev_time_min}
          onChange={(e) => set("dev_time_min", e.target.value)}
          placeholder="optional"
        />
      </label>
      <TimeSuggestions
        film={draft.film_id}
        ei={draft.ei}
        developer={draft.developer_id}
        rollId={roll?.id}
        onPick={(minutes) => set("dev_time_min", minutes)}
      />
      <label className="half">
        Developed on
        <input
          type="date"
          value={draft.dev_date}
          onChange={(e) => set("dev_date", e.target.value)}
          required
        />
      </label>
      <div className="half">
        <RefSelect
          kind="filters"
          label="Filter"
          value={draft.filter_id}
          onChange={(id) => set("filter_id", id)}
          emptyLabel="None"
        />
      </div>
      <label>
        Subject
        <input value={draft.subject} onChange={(e) => set("subject", e.target.value)} />
      </label>
      <label>
        Notes
        <textarea value={draft.notes} onChange={(e) => set("notes", e.target.value)} rows={3} />
      </label>
      <label>
        Source
        <select value={draft.source} onChange={(e) => set("source", e.target.value as RollDraft["source"])}>
          <option value="factory">Factory roll</option>
          <option value="bulk">Loaded from bulk</option>
        </select>
      </label>
      <label className="check">
        <input
          type="checkbox"
          checked={draft.counts_against_stock}
          onChange={(e) => set("counts_against_stock", e.target.checked)}
        />
        Counts against stock
      </label>

      <div className="save-row">
        {saved && <p role="status">Roll logged.</p>}
        {localError && (
          <p role="alert" className="error">
            {localError}
          </p>
        )}
        <ErrorNote error={mutation.error} />
        {remove.isError && (
          <p role="alert" className="error">
            {remove.error.message}
          </p>
        )}
        <button type="submit" className="button primary" disabled={mutation.isPending}>
          {editing ? "Save changes" : "Log roll"}
        </button>
        {!editing && hasContent(draft) && (
          <button type="button" className="button" onClick={clearForm}>
            Clear
          </button>
        )}
        {editing && (
          <>
            <button type="button" className="button" onClick={onDone}>
              Cancel
            </button>
            <button
              type="button"
              className="button danger"
              disabled={remove.isPending}
              onClick={() => {
                if (window.confirm("Delete this roll? This cannot be undone.")) {
                  remove.mutate(roll.id, { onSuccess: () => onDone?.() });
                }
              }}
            >
              Delete
            </button>
          </>
        )}
      </div>
    </form>
  );
}
