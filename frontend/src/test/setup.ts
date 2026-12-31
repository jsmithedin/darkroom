import "@testing-library/jest-dom/vitest";
import { cleanup, configure } from "@testing-library/react";
import { afterEach } from "vitest";

// Film boxes are drawings with lettering on them. They are hidden from assistive tech, and text
// queries should look past them to the real text too.
configure({ defaultIgnore: "script, style, svg *" });

afterEach(() => cleanup());
