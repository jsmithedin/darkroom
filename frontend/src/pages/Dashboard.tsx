import { PastYears } from "./stats/PastYears";
import { ThisYear } from "./stats/ThisYear";
import { useAddress } from "./stats/useAddress";

const TABS = [
  { tab: "year", label: "This year" },
  { tab: "past", label: "Past years" },
] as const;

export function Dashboard() {
  const [tab, setTab] = useAddress("tab", ["year", "past"]);
  return (
    <div className="dashboard wide">
      <header className="page-head">
        <h1>Stats</h1>
        <div className="tabs" role="tablist" aria-label="Period">
          {TABS.map((t) => (
            <button
              key={t.tab}
              type="button"
              role="tab"
              aria-selected={tab === t.tab}
              className={tab === t.tab ? "tab active" : "tab"}
              onClick={() => setTab(t.tab)}
            >
              {t.label}
            </button>
          ))}
        </div>
      </header>
      {tab === "past" ? <PastYears /> : <ThisYear />}
    </div>
  );
}
