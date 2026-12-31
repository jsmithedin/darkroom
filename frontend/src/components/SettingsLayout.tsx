import { Outlet } from "react-router-dom";
import { TabLinks } from "./TabLinks";

/** Tabs shared by the settings screens. */
export function SettingsLayout() {
  return (
    <>
      <h1>Settings</h1>
      <TabLinks
        label="Settings sections"
        links={[
          { to: "/settings", label: "Access tokens" },
          { to: "/settings/bulk", label: "Bulk film" },
        ]}
      />
      <Outlet />
    </>
  );
}
