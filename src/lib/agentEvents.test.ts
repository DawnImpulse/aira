// bun test src/lib/agentEvents.test.ts
import { expect, test } from "bun:test";
import { emptyTree, fold, normalize } from "./agentEvents";

const start = (id: string) => ({ kind: "sub_start" as const, id, type: "general-purpose" });

test("a Stop reaps running subagents Claude no longer lists as alive (killed by Ctrl+C, no SubagentStop)", () => {
  const h = emptyTree();
  fold(h, [{ kind: "prompt" }, start("a"), start("b")]);
  expect(fold(h, [{ kind: "stop", live: ["b"] }])).toBe("idle");
  expect(h.nodes.get("a")!.running).toBe(false);
  expect(h.nodes.get("b")!.running).toBe(true);
  fold(h, [{ kind: "stop" }]); // no list (other agents): nothing reaped
  expect(h.nodes.get("b")!.running).toBe(true);
});

test("sub_active revives a known node only; internal agents without sub_start never appear", () => {
  const h = emptyTree();
  fold(h, [start("a"), { kind: "sub_stop", id: "a" }, { kind: "sub_active", id: "a" }, { kind: "sub_active", id: "ghost" }]);
  expect(h.nodes.get("a")!.running).toBe(true);
  expect(h.nodes.has("ghost")).toBe(false);
});

test("Claude's Stop payload yields the live subagent ids", () => {
  const bg = [{ id: "x", type: "subagent", status: "running" }, { id: "z", type: "shell", status: "running" }];
  expect(normalize("claude", { hook_event_name: "Stop", background_tasks: bg } as never)).toEqual([{ kind: "stop", live: ["x", "z"] }]);
  expect(normalize("claude", { hook_event_name: "Stop" } as never)).toEqual([{ kind: "stop", live: undefined }]);
});
