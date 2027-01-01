import { useEffect, useRef, useState } from "react";
import type { LoadedRoll } from "../api/loaded";
import { Confirm } from "../components/Confirm";
import { LoadedRolls } from "../components/LoadedRolls";
import { RecentRolls } from "../components/RecentRolls";
import { RollForm } from "../components/RollForm";
import { hasDraft } from "../lib/draft";

export function LogRoll() {
  // the loaded roll being developed; the count gives the form a fresh start on every tap
  const [start, setStart] = useState<{ roll: LoadedRoll; count: number } | null>(null);
  // the one waiting for an answer, when it would replace what has been typed
  const [replacing, setReplacing] = useState<LoadedRoll | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);

  function develop(roll: LoadedRoll) {
    setStart((s) => ({ roll, count: (s?.count ?? 0) + 1 }));
  }

  useEffect(() => {
    if (!start) return;
    heading.current?.focus({ preventScroll: true });
    heading.current?.scrollIntoView?.({ block: "start" }); // the form may be well below the lists
  }, [start]);

  return (
    <>
      <h1>Log</h1>
      <LoadedRolls onDevelop={(roll) => (hasDraft() ? setReplacing(roll) : develop(roll))} />
      {replacing && (
        <Confirm
          title="Replace the entry you have started?"
          action="Replace"
          focusAfter={heading}
          onConfirm={() => develop(replacing)}
          onClose={() => setReplacing(null)}
        />
      )}
      <div className="notebook wide">
        <section>
          <h2 ref={heading} tabIndex={-1}>
            Log a roll
          </h2>
          <RollForm key={start?.count ?? 0} start={start?.roll} />
        </section>
        <RecentRolls />
      </div>
    </>
  );
}
