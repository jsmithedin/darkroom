import { LoadedRolls } from "../components/LoadedRolls";
import { RecentRolls } from "../components/RecentRolls";
import { RollForm } from "../components/RollForm";

export function LogRoll() {
  return (
    <>
      <h1>Log</h1>
      <LoadedRolls />
      <div className="notebook wide">
        <section>
          <h2>Log a roll</h2>
          <RollForm />
        </section>
        <RecentRolls />
      </div>
    </>
  );
}
