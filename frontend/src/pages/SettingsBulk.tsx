import { type FormEvent, useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  type BulkRoll,
  useBulkRolls,
  useDeleteBulkRoll,
  useSettings,
  useUpdateSettings,
} from "../api/stock";
import { BulkMeter } from "../components/BulkMeter";
import { ConfirmButton } from "../components/Confirm";
import { ErrorNote } from "../components/ErrorNote";
import { Loading } from "../components/Loading";
import { SpoolForm } from "../components/SpoolForm";
import { FilmBox, filmAccent } from "../filmboxes/FilmBox";
import { formatPounds } from "../lib/format";

const isWhole = (s: string) => /^\d{1,5}$/.test(s) && Number(s) > 0;

function BulkMathsForm() {
  const settings = useSettings();
  const update = useUpdateSettings();
  const [leader, setLeader] = useState("");
  const [pitch, setPitch] = useState("");
  const [timezone, setTimezone] = useState("");
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    if (settings.data) {
      setLeader(String(settings.data.leader_mm));
      setPitch(String(settings.data.frame_pitch_mm));
      setTimezone(settings.data.timezone);
    }
  }, [settings.data]);

  function submit(e: FormEvent) {
    e.preventDefault();
    setSaved(false);
    update.mutate(
      { leader_mm: Number(leader), frame_pitch_mm: Number(pitch), timezone: timezone.trim() },
      { onSuccess: () => setSaved(true) },
    );
  }

  return (
    <form onSubmit={submit} className="stack form-grid" aria-label="Bulk film maths">
      <h2>Bulk film maths</h2>
      <p className="small">
        A 36-exposure cassette uses the leader plus 36 frames. Changing these never alters loads
        already recorded; it only changes the live estimates.
      </p>
      <Label>
        Leader per cassette (mm)
        <Input inputMode="numeric" value={leader} onChange={(e) => setLeader(e.target.value)} />
      </Label>
      <Label>
        Frame pitch (mm per exposure)
        <Input inputMode="numeric" value={pitch} onChange={(e) => setPitch(e.target.value)} />
      </Label>
      <Label>
        Timezone
        <Input value={timezone} onChange={(e) => setTimezone(e.target.value)} />
      </Label>
      <Button
        type="submit"
        size="lg"
        disabled={update.isPending || !isWhole(leader) || !isWhole(pitch) || !timezone.trim()}
      >
        Save
      </Button>
      {saved && <p role="status">Saved.</p>}
      <ErrorNote error={update.error} />
    </form>
  );
}

function SpoolCard({ spool }: { spool: BulkRoll }) {
  const [editing, setEditing] = useState(false);
  const remove = useDeleteBulkRoll();
  if (editing) {
    return (
      <li>
        <SpoolForm
          spool={spool}
          onSaved={() => setEditing(false)}
          onCancel={() => setEditing(false)}
        />
      </li>
    );
  }
  return (
    <li className={`boxed${spool.finished ? " muted" : ""}`}>
      <FilmBox film={spool.film} format="35mm" />
      <div className="record">
        <div className="record-head">
          <strong>{spool.label}</strong>
          {spool.finished && <Badge variant="secondary">finished</Badge>}
        </div>
        <div className="small">
          {spool.film.name}, {spool.cassettes_loaded} cassettes loaded
          {spool.cost_per_36_pence !== null
            ? `, ${formatPounds(spool.cost_per_36_pence)} per 36`
            : ", unpriced"}
        </div>
        <BulkMeter
          left_mm={spool.left_mm}
          length_mm={spool.length_mm}
          exposures_left={spool.exposures_left}
          accent={filmAccent(spool.film.name)}
        />
        <div className="actions">
          <Button variant="secondary" onClick={() => setEditing(true)}>
            Edit
          </Button>
          <ConfirmButton
            variant="destructive"
            disabled={remove.isPending}
            title={`Delete "${spool.label}"?`}
            onConfirm={() => remove.mutate(spool.id)}
          >
            Delete
          </ConfirmButton>
        </div>
        <ErrorNote error={remove.error} />
      </div>
    </li>
  );
}

export function SettingsBulk() {
  const spools = useBulkRolls({ includeFinished: true });
  return (
    <>
      <BulkMathsForm />
      <section aria-label="Bulk spools">
        <h2>Spools</h2>
        <p className="small">
          Buying a new spool is recorded on the <Link to="/purchases">Purchases</Link> screen.
          Edit or delete existing ones here.
        </p>
        {spools.isPending && <Loading boxed />}
        {spools.data && spools.data.length === 0 && <p>No bulk spools yet.</p>}
        <ul className="cards">
          {spools.data?.map((b) => <SpoolCard key={b.id} spool={b} />)}
        </ul>
      </section>
    </>
  );
}
