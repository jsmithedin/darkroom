import { render } from "@testing-library/react";
import { expect, it } from "vitest";
import { DESIGNS, wrapName } from "./designs";
import { FilmBox, filmAccent, findDesign } from "./FilmBox";

const letters = (name: string, format?: string) =>
  render(<FilmBox film={{ name }} format={format} />).container.textContent;

it.each([
  ["Ilford HP5", "HP5"],
  ["Ilford HP5+", "HP5"],
  ["hp5 plus 400", "HP5"],
  ["Ilford FP4", "FP4"],
  ["Ilford Pan F Plus 50", "PANF"],
  ["Ilford Delta 100", "DELTA100"],
  ["Ilford Delta Professional 3200", "DELTA3200"],
  ["Fomapan 100", "FOMAPAN100"],
  ["Foma 400", "FOMAPAN400"],
  ["Kodak T-Max", "400 TMAX"],
  ["Kodak TMax 400", "400 TMAX"],
  ["Kodak Tri-X", "400TX"],
  ["Kodak ProImage", "Pro Image 100"],
  ["Fujifilm Color", "FUJIFILM100"],
  ["Fujifilm 200", "FUJIFILM200"],
  ["Fujifilm Provia F", "PROVIA 100F"],
  ["Harman Phoenix II", "PHOENIX"],
  ["Cinestil BWxx", "CineStill"],
  ["CineStill BwXX", "CineStill"],
  ["Lomography Turquoise", "TURQUOISE"],
  ["Film Washi F", "FFILM WASHI"],
])("%s gets its own box", (name, lettering) => {
  expect(findDesign(name)).toBeDefined();
  expect(letters(name)!.replaceAll(/profi line(classic|action)/g, "")).toContain(lettering);
});

it.each([
  "Harman Phoenix", // the first Phoenix had a different box
  "Kodak T-Max 100",
  "Kodak TMax P3200",
  "Kodak Portra 400",
  "Rollei Superpan 200",
  "Rollei RPX 400",
  "Golden Hour 200",
  "Test",
])("%s does not borrow another film's box", (name) => {
  expect(findDesign(name)).toBeUndefined();
  expect(letters(name)).toBe(wrapName(name, 104).join(""));
});

it("matches each film to exactly one drawing", () => {
  for (const name of ["Fomapan 200", "Kentmere 100", "Kodak Gold", "Ilford SFX 200", "Harman Red"]) {
    expect(DESIGNS.filter((d) => d.match.test(name))).toHaveLength(1);
  }
});

it("keeps a long name on a plain box to three lines that fit", () => {
  expect(wrapName("Les Ateliers Marinette M101", 104)).toEqual(["Les Ateliers", "Marinette", "M101"]);
  const long = wrapName("Supercalifragilistic Experimental Orthochromatic Reversal Stock", 104);
  expect(long).toHaveLength(3);
  for (const line of long) expect(line.length).toBeLessThanOrEqual(14);
  expect(long[2]).toMatch(/…$/);
});

it("is long for medium format, short otherwise, and hidden from assistive tech", () => {
  const box = (format?: string) =>
    render(<FilmBox film={{ name: "Ilford HP5" }} format={format} />).container.querySelector("svg")!;
  expect(box("120")).toHaveAttribute("viewBox", "0 0 156 70");
  expect(box("35mm")).toHaveAttribute("viewBox", "0 0 104 70");
  expect(box("110")).toHaveAttribute("viewBox", "0 0 104 70");
  expect(box()).toHaveAttribute("aria-hidden", "true");
});

it("gives every gradient its own id, so one hidden box cannot blank another", () => {
  const { container } = render(
    <>
      <FilmBox film={{ name: "Kentmere 100" }} />
      <FilmBox film={{ name: "Kentmere 100" }} />
    </>,
  );
  const ids = [...container.querySelectorAll("linearGradient")].map((g) => g.id);
  expect(new Set(ids).size).toBe(2);
  expect(container.querySelector("rect")).toHaveAttribute("fill", `url(#${ids[0]})`);
});

it("has a neutral accent for a film with no drawing", () => {
  expect(filmAccent("Mystery 400")).toBe("#a9a9a6");
  expect(filmAccent("Ilford HP5")).not.toBe("#a9a9a6");
});
