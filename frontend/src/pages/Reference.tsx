import { Navigate, useParams } from "react-router-dom";
import { REF_KINDS } from "../api/reference";
import { RefList } from "../components/RefList";
import { TabLinks } from "../components/TabLinks";

export function Reference() {
  const { kind } = useParams();
  const current = REF_KINDS.find((k) => k.kind === kind);
  if (!current) return <Navigate to="/reference/cameras" replace />;

  return (
    <>
      <h1>Reference</h1>
      <TabLinks
        label="Reference lists"
        links={REF_KINDS.map((k) => ({ to: `/reference/${k.kind}`, label: k.label }))}
      />
      <RefList key={current.kind} kind={current.kind} singular={current.singular} />
    </>
  );
}
