import { expect, it } from "vitest";
import { ControllerInput } from "./controller";
const pad = (indices: number[] = [], axes = [0, 0]) => ({ buttons: Array.from({ length: 16 }, (_, i) => ({ pressed: indices.includes(i) })), axes });
it("select is edge triggered and cannot repeatedly launch while held", () => {
  const input = new ControllerInput(); expect(input.read(pad([0]), 0)).toEqual(["select"]);
  expect(input.read(pad([0]), 1000)).toEqual([]); input.read(pad(), 1100);
  expect(input.read(pad([0]), 1200)).toEqual(["select"]);
});
it("D-pad repeats only after the initial delay and interval", () => {
  const input = new ControllerInput(); expect(input.read(pad([15]), 0)).toEqual(["right"]);
  expect(input.read(pad([15]), 350)).toEqual([]); expect(input.read(pad([15]), 400)).toEqual(["right"]);
  expect(input.read(pad([15]), 500)).toEqual([]); expect(input.read(pad([15]), 540)).toEqual(["right"]);
});
it("ignores stick drift and handles back/shoulder edges", () => {
  const input = new ControllerInput(); expect(input.read(pad([], [0.3, -0.2]), 0)).toEqual([]);
  expect(input.read(pad([1, 5], [-0.8, 0]), 10)).toEqual(["left", "back", "next"]);
  expect(input.read(pad([1, 5], [-0.8, 0]), 20)).toEqual([]);
});
