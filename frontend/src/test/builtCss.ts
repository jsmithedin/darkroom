import type { TestProject } from "vitest/node";
import { build } from "vite";

declare module "vitest" {
  interface ProvidedContext {
    builtCss: string;
  }
}

/** Builds the app's stylesheet once per run, so that tests can check the sizes Tailwind gives. */
export default async function setup(project: TestProject) {
  const result = await build({ logLevel: "error", build: { write: false } });
  const outputs = (Array.isArray(result) ? result : [result]).flatMap((r) => ("output" in r ? r.output : []));
  const css = outputs.flatMap((o) => (o.type === "asset" && o.fileName.endsWith(".css") ? [String(o.source)] : []));
  if (!css.length) throw new Error("the build made no stylesheet");
  project.provide("builtCss", css.join("\n"));
}
