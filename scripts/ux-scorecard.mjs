// Combine recorded human observations with a fixed rubric. Never infer
// usability from screenshot similarity or an automated activation alone.
import { readFile } from "node:fs/promises";

const rubric = {
  visual: [10, "hierarchy", "contrast", "noClipping"],
  navigation: [10, "findSettings", "findResource", "restoreContext"],
  editing: [15, "insertText", "rename", "selection", "clipboard", "undo"],
  construction: [15, "blank", "template", "run", "return", "restore"],
  behavior: [10, "field", "binding", "condition"],
  recovery: [10, "fix", "noSilentFailures", "noLostWork"],
  accessibility: [10, "keyboard", "speech", "ime", "focus", "displays"],
  performance: [10, "feedback", "panels", "properties", "undoLatency", "drag"],
  parity: [5, "windows", "browser"],
  onboarding: [5, "firstApp"],
};
const limits = {
  insertText: 2,
  undo: 1,
  blank: 3,
  template: 3,
  run: 1,
  return: 1,
  restore: 1,
  field: 4,
  binding: 3,
  condition: 60,
  fix: 15,
};
const latency = new Set(["feedback", "panels", "properties", "undoLatency"]);
function passed(key, value) {
  if (Object.hasOwn(limits, key) || latency.has(key) || key === "drag" || key === "firstApp") {
    if (!Number.isFinite(value) || value < 0) throw Error(`${key}: expected a nonnegative measurement`);
    if (latency.has(key)) return value < 50;
    if (key === "drag") return value >= 60;
    if (key === "firstApp") return value < 600;
    return value <= limits[key];
  }
  if (typeof value !== "boolean") throw Error(`${key}: expected true or false`);
  return value;
}

const file = process.argv[2];
const checks = Object.values(rubric).flatMap(([, ...keys]) => keys);
if (!file) {
  console.log(
    JSON.stringify(
      {
        candidate: "",
        critical: null,
        observations: Object.fromEntries(checks.map((key) => [key, { value: null, evidence: "" }])),
      },
      null,
      2,
    ),
  );
} else {
  const { candidate, critical, observations } = JSON.parse(await readFile(file, "utf8"));
  if (!candidate?.trim() || !observations) throw Error("Supply the tested candidate and observations");
  const missing = [],
    failed = [],
    dimensions = {};
  let total = 0;
  for (const [name, [weight, ...keys]] of Object.entries(rubric)) {
    let successes = 0,
      measured = 0;
    for (const key of keys) {
      const entry = observations[key];
      if (entry?.value == null || !entry.evidence?.trim()) {
        missing.push(key);
        continue;
      }
      measured++;
      if (passed(key, entry.value)) successes++;
      else failed.push(key);
    }
    const points = (weight * successes) / keys.length;
    total += points;
    dimensions[name] = {
      weight,
      measured,
      required: keys.length,
      points: measured === keys.length ? points : null,
    };
  }
  if (typeof critical !== "boolean") missing.push("critical");
  const score = missing.length ? null : Number(total.toFixed(2));
  const eligible =
    score !== null &&
    total >= 95 &&
    !critical &&
    !failed.includes("noLostWork") &&
    !failed.includes("noSilentFailures");
  console.log(JSON.stringify({ candidate, dimensions, missing, failed, score, eligible }, null, 2));
  if (!eligible) process.exitCode = 1;
}
