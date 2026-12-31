import { type FormEvent, useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { CheckField } from "./CheckField";
import { type BulkRoll, type BulkRollInput, useSaveBulkRoll } from "../api/stock";
import { metresInput, parseMetres, parsePounds, poundsInput } from "../lib/format";
import { ErrorNote } from "./ErrorNote";
import { RefSelect } from "./RefSelect";
import { todayLocal } from "./RollForm";

interface Props {
  /** Present when editing an existing spool. */
  spool?: BulkRoll;
  /** A new purchase: hides "used before tracking" and "finished", and defaults the date to today. */
  simple?: boolean;
  onSaved: () => void;
  /** When given, a Cancel button is shown. */
  onCancel?: () => void;
}

/** Add or edit a bulk spool. Lengths are entered in metres and prices in pounds. */
export function SpoolForm({ spool, simple = false, onSaved, onCancel }: Props) {
  const save = useSaveBulkRoll(spool?.id);
  const [label, setLabel] = useState(spool?.label ?? "");
  const [filmId, setFilmId] = useState(spool?.film.id ?? "");
  const [length, setLength] = useState(spool ? metresInput(spool.length_mm) : "");
  const [cost, setCost] = useState(
    spool?.cost_pence != null ? poundsInput(spool.cost_pence) : "",
  );
  const [supplier, setSupplier] = useState(spool?.supplier ?? "");
  const [boughtOn, setBoughtOn] = useState(spool?.bought_on ?? (simple ? todayLocal() : ""));
  const [usedBefore, setUsedBefore] = useState(spool ? metresInput(spool.used_before_mm) : "0");
  const [finished, setFinished] = useState(spool?.finished ?? false);
  const [notes, setNotes] = useState(spool?.notes ?? "");

  const lengthMm = parseMetres(length);
  const usedMm = parseMetres(usedBefore);
  const costPence = cost.trim() === "" ? null : parsePounds(cost);
  const valid =
    label.trim() !== "" &&
    filmId !== "" &&
    lengthMm !== null &&
    lengthMm > 0 &&
    usedMm !== null &&
    (cost.trim() === "" || costPence !== null);

  function submit(e: FormEvent) {
    e.preventDefault();
    if (!valid || lengthMm === null || usedMm === null) return;
    const body: BulkRollInput = {
      label: label.trim(),
      film_id: filmId,
      length_mm: lengthMm,
      cost_pence: costPence,
      supplier: supplier.trim() || null,
      bought_on: boughtOn || null,
      used_before_mm: usedMm,
      finished,
      notes: notes.trim() || null,
    };
    save.mutate(body, { onSuccess: onSaved });
  }

  return (
    <form onSubmit={submit} className="stack form-grid" aria-label={spool ? "Edit spool" : "Add spool"}>
      <Label>
        Label
        <Input value={label} onChange={(e) => setLabel(e.target.value)} required maxLength={100} />
      </Label>
      <RefSelect kind="films" label="Film" value={filmId} onChange={setFilmId} required />
      <Label>
        Length (m)
        <Input inputMode="decimal" value={length} onChange={(e) => setLength(e.target.value)} required />
      </Label>
      {!simple && (
        <Label>
          Used before tracking (m)
          <Input
            inputMode="decimal"
            value={usedBefore}
            onChange={(e) => setUsedBefore(e.target.value)}
          />
        </Label>
      )}
      <Label>
        Price (£, optional)
        <Input inputMode="decimal" value={cost} onChange={(e) => setCost(e.target.value)} />
      </Label>
      <Label>
        Supplier (optional)
        <Input value={supplier} onChange={(e) => setSupplier(e.target.value)} />
      </Label>
      <Label>
        Bought on (optional)
        <Input type="date" value={boughtOn} onChange={(e) => setBoughtOn(e.target.value)} />
      </Label>
      {!simple && (
        <CheckField checked={finished} onChange={setFinished}>
          Finished
        </CheckField>
      )}
      <Label>
        Notes
        <Input value={notes} onChange={(e) => setNotes(e.target.value)} />
      </Label>
      <div className="row">
        <Button type="submit" size="lg" disabled={!valid || save.isPending}>
          {spool ? "Save spool" : simple ? "Record spool" : "Add spool"}
        </Button>
        {onCancel && (
          <Button variant="secondary" onClick={onCancel}>
            Cancel
          </Button>
        )}
      </div>
      <ErrorNote error={save.error} />
    </form>
  );
}
