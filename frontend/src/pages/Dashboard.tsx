import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { PastYears } from "./stats/PastYears";
import { ThisYear } from "./stats/ThisYear";
import { useAddress } from "./stats/useAddress";

export function Dashboard() {
  const [tab, setTab] = useAddress("tab", ["year", "past"]);
  return (
    <Tabs className="dashboard wide" value={tab} onValueChange={setTab}>
      <header className="page-head">
        <h1>Stats</h1>
        <TabsList aria-label="Period">
          <TabsTrigger value="year">This year</TabsTrigger>
          <TabsTrigger value="past">Past years</TabsTrigger>
        </TabsList>
      </header>
      <TabsContent className="dashboard" value="year">
        <ThisYear />
      </TabsContent>
      <TabsContent className="dashboard" value="past">
        <PastYears />
      </TabsContent>
    </Tabs>
  );
}
