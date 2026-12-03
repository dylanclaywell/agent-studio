// Records real Claude Code stream-json sessions as test fixtures for the session
// controller. Run when the CLI version changes, then diff the fixtures.
//
//   node scripts/record-cli-fixtures.mjs [path-to-claude]
//   node scripts/record-cli-fixtures.mjs --rescrub   (re-scrub existing files only)
//   node scripts/record-cli-fixtures.mjs --only question,plan
//       (record only these scenarios; the others' files and meta.json entries are kept,
//        and each scenario's entry says which CLI version recorded it)
//
// Spends a small amount of money (uses haiku, capped by --max-budget-usd). Every
// session runs in a throwaway git repository in the temp directory. User settings
// are not loaded (--setting-sources project,local), so personal hooks and plugins
// stay out of the fixtures. Paths, user name and email addresses are scrubbed. Tool
// input streams in small pieces that can split a path, so each tool call's pieces are
// joined before scrubbing: the first piece carries the whole input, the rest are empty.
//
// Output, per scenario in src-tauri/tests/fixtures/cli/:
//   <name>.stdout.jsonl  every line the CLI printed, in order
//   <name>.stdin.jsonl   every line sent to the CLI, in order
// plus meta.json with the CLI version and the arguments used.

import { spawn, execFileSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import readline from "node:readline";

const args = process.argv.slice(2);
const onlyIndex = args.indexOf("--only");
const ONLY = onlyIndex >= 0 ? new Set(args[onlyIndex + 1].split(",")) : null;
const CLAUDE =
  args.find((a, i) => !a.startsWith("--") && (onlyIndex < 0 || i !== onlyIndex + 1)) ??
  path.join(os.homedir(), ".local", "bin", "claude.exe");
const OUT_DIR = path.resolve(import.meta.dirname, "..", "src-tauri", "tests", "fixtures", "cli");
const TURN_TIMEOUT_MS = 180_000;

if (args.includes("--rescrub")) {
  rescrub();
  process.exit(0);
}

const version = execFileSync(CLAUDE, ["--version"], { encoding: "utf8" }).trim();
const repo = makeTempRepo();
const scrub = makeScrubber([
  [repo, "<REPO>"],
  [os.tmpdir(), "<TMP>"],
  [os.homedir(), "<HOME>"],
]);

function baseArgs(mode) {
  return [
    "-p",
    "--input-format", "stream-json",
    "--output-format", "stream-json",
    "--verbose",
    "--include-partial-messages",
    "--permission-prompt-tool", "stdio",
    "--permission-mode", mode,
    "--setting-sources", "project,local",
    "--model", "haiku",
    "--max-budget-usd", "0.50",
  ];
}

function makeTempRepo() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "as-fixture-"));
  const git = (...a) => execFileSync("git", a, { cwd: dir, stdio: "ignore" });
  git("init", "-b", "main");
  git("config", "user.name", "Fixture");
  git("config", "user.email", "fixture@example.com");
  fs.writeFileSync(path.join(dir, "README.md"), "# Fixture repo\n");
  git("add", ".");
  git("commit", "-m", "init");
  return fs.realpathSync.native(dir);
}

function makeScrubber(pairs) {
  const rules = [];
  const esc = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  for (const [raw, label] of pairs) {
    // Longest first, so <REPO> wins over <TMP> and <TMP> over <HOME>.
    // Also the form with the user name already replaced, from an earlier partial scrub.
    const forms = [raw, raw.replace(new RegExp(esc(os.userInfo().username), "gi"), "<USER>")];
    for (const form of forms) {
      // Plain, forward slashes, escaped once (in a JSON string) and twice (JSON inside
      // a JSON string, as in streamed tool input).
      const once = form.replaceAll("\\", "\\\\");
      const twice = once.replaceAll("\\", "\\\\");
      for (const variant of new Set([form, form.replaceAll("\\", "/"), once, twice])) {
        rules.push([new RegExp(esc(variant), "gi"), label]);
      }
    }
  }
  // Fixture repos from earlier recordings, whose exact paths are no longer known.
  rules.push([/<TMP>(?:\\+|\/)as-fixture-[A-Za-z0-9]+/g, "<REPO>"]);
  // Emails before the user name, or "<USER>@domain" would no longer look like an email.
  rules.push([/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g, "<EMAIL>"]);
  rules.push([new RegExp(esc(os.userInfo().username), "gi"), "<USER>"]);
  const text = (line) => rules.reduce((s, [re, label]) => s.replace(re, label), line);
  return (line) => {
    try {
      return text(JSON.stringify(redactFields(JSON.parse(line))));
    } catch {
      return text(line);
    }
  };
}

/**
 * Joins each streamed tool input (its input_json_delta pieces) into the first piece and
 * empties the rest, so scrubbing sees whole paths. Line count and order are unchanged.
 */
function joinInputDeltas(lines) {
  const events = lines.map((l) => {
    try {
      return JSON.parse(l);
    } catch {
      return null;
    }
  });
  const open = new Map(); // block index -> line positions of its pieces
  const flush = (positions) => {
    const full = positions.map((p) => events[p].event.delta.partial_json).join("");
    positions.forEach((p, i) => (events[p].event.delta.partial_json = i === 0 ? full : ""));
  };
  events.forEach((ev, pos) => {
    const e = ev?.type === "stream_event" ? ev.event : null;
    if (e?.type === "content_block_delta" && e.delta?.type === "input_json_delta") {
      if (!open.has(e.index)) open.set(e.index, []);
      open.get(e.index).push(pos);
    } else if (e?.type === "content_block_stop" && open.has(e.index)) {
      flush(open.get(e.index));
      open.delete(e.index);
    } else if (e?.type === "message_start") {
      open.forEach(flush);
      open.clear();
    }
  });
  open.forEach(flush);
  return events.map((ev, i) => (ev ? JSON.stringify(ev) : lines[i]));
}

/** Re-applies scrubbing to the existing fixture files, without recording. */
function rescrub() {
  const scrub = makeScrubber([
    [os.tmpdir(), "<TMP>"],
    [os.homedir(), "<HOME>"],
  ]);
  for (const name of fs.readdirSync(OUT_DIR).filter((n) => n.endsWith(".jsonl"))) {
    const file = path.join(OUT_DIR, name);
    let lines = fs.readFileSync(file, "utf8").split("\n").filter((l) => l !== "");
    if (name.endsWith(".stdout.jsonl")) lines = joinInputDeltas(lines);
    fs.writeFileSync(file, lines.map(scrub).join("\n") + "\n");
    console.log(`rescrubbed ${name}`);
  }
}

/** Replaces account details the initialize response carries, keeping the shape. */
function redactFields(value) {
  if (Array.isArray(value)) return value.map(redactFields);
  if (value === null || typeof value !== "object") return value;
  const out = {};
  for (const [k, v] of Object.entries(value)) {
    if (k === "account" && v && typeof v === "object") {
      out[k] = Object.fromEntries(Object.keys(v).map((f) => [f, `<${f.toUpperCase()}>`]));
    } else if (/organization_uuid|org_uuid|account_uuid/i.test(k) && typeof v === "string") {
      out[k] = "00000000-0000-0000-0000-000000000000";
    } else {
      out[k] = redactFields(v);
    }
  }
  return out;
}

/** One CLI process with recorded stdin/stdout and simple waiting helpers. */
class Session {
  constructor(name, args, onPermission) {
    this.name = name;
    this.args = args;
    this.onPermission = onPermission;
    this.out = [];
    this.in = [];
    this.events = [];
    this.waiters = [];
    this.proc = spawn(CLAUDE, args, { cwd: repo, stdio: ["pipe", "pipe", "pipe"] });
    this.proc.stderr.on("data", (d) => process.stderr.write(`[${name} stderr] ${d}`));
    this.exited = new Promise((r) => this.proc.on("exit", (code) => r(code)));
    readline.createInterface({ input: this.proc.stdout }).on("line", (line) => this.onLine(line));
  }

  onLine(line) {
    this.out.push(line);
    let ev;
    try {
      ev = JSON.parse(line);
    } catch {
      console.warn(`[${this.name}] non-JSON line: ${line.slice(0, 120)}`);
      return;
    }
    this.events.push(ev);
    if (ev.type === "control_request" && ev.request?.subtype === "can_use_tool") {
      const res = this.onPermission(ev.request);
      console.log(`[${this.name}] can_use_tool ${ev.request.tool_name} -> ${res.behavior}`);
      this.send({
        type: "control_response",
        response: { subtype: "success", request_id: ev.request_id, response: res },
      });
    } else if (ev.type === "control_request") {
      console.warn(`[${this.name}] unhandled control_request ${ev.request?.subtype}`);
    }
    this.waiters = this.waiters.filter((w) => !(w.pred(ev) && (w.resolve(ev), true)));
  }

  send(obj) {
    const line = JSON.stringify(obj);
    this.in.push(line);
    this.proc.stdin.write(line + "\n");
  }

  waitFor(pred, what) {
    const seen = this.events.find(pred);
    if (seen) return Promise.resolve(seen);
    return new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error(`[${this.name}] timed out waiting for ${what}`)), TURN_TIMEOUT_MS);
      this.waiters.push({ pred, resolve: (ev) => (clearTimeout(t), resolve(ev)) });
    });
  }

  async initialize() {
    this.send({ type: "control_request", request_id: "init-1", request: { subtype: "initialize" } });
    await this.waitFor((e) => e.type === "control_response" && e.response?.request_id === "init-1", "initialize response");
  }

  async turn(sessionId, text) {
    const before = this.events.filter((e) => e.type === "result").length;
    this.send({ type: "user", message: { role: "user", content: text }, parent_tool_use_id: null, session_id: sessionId });
    let n = 0;
    return this.waitFor((e) => e.type === "result" && ++n > before, "result");
  }

  async close() {
    this.proc.stdin.end();
    const code = await Promise.race([this.exited, new Promise((r) => setTimeout(() => r("timeout"), 15_000))]);
    if (code === "timeout") this.proc.kill();
    fs.writeFileSync(
      path.join(OUT_DIR, `${this.name}.stdout.jsonl`),
      joinInputDeltas(this.out).map(scrub).join("\n") + "\n",
    );
    fs.writeFileSync(path.join(OUT_DIR, `${this.name}.stdin.jsonl`), this.in.map(scrub).join("\n") + "\n");
    // total_cost_usd is a running total for the process, so the last result has it all.
    const cost = this.events.filter((e) => e.type === "result").at(-1)?.total_cost_usd ?? 0;
    console.log(`[${this.name}] ${this.out.length} lines, exit ${code}, cost $${cost.toFixed(4)}`);
    return { args: this.args.map(scrub), exit: code, cost };
  }
}

const allow = (req, extra = {}) => ({ behavior: "allow", updatedInput: req.input, ...extra });

// --- Scenarios -------------------------------------------------------------

/** Handshake plus one turn with no tools. Its session is resumed later. */
async function basic() {
  const id = randomUUID();
  const s = new Session("basic", [...baseArgs("manual"), "--session-id", id], () => ({ behavior: "deny", message: "no tools" }));
  await s.initialize();
  await s.turn(id, "Reply with exactly the word: pineapple");
  return { id, meta: await s.close() };
}

/**
 * Manual mode. Turn 1: a Write, allowed with the CLI's permission_suggestions
 * returned as updatedPermissions ("allow for this session"). Turn 2: a second
 * Write, which should not prompt if those suggestions were applied. Turn 3: a
 * Bash command that is not read-only (read-only ones never prompt), denied with a
 * message.
 */
async function permissions() {
  const id = randomUUID();
  let writes = 0;
  const s = new Session("permissions", [...baseArgs("manual"), "--session-id", id], (req) => {
    if (req.tool_name === "Write" && writes++ === 0) {
      return allow(req, { updatedPermissions: req.permission_suggestions ?? [] });
    }
    if (req.tool_name === "Write") return allow(req);
    return { behavior: "deny", message: "Not now. Tell me you were denied and stop." };
  });
  await s.initialize();
  await s.turn(id, "Use the Write tool to create a.txt containing the text: a. Do nothing else.");
  await s.turn(id, "Use the Write tool to create b.txt containing the text: b. Do nothing else.");
  await s.turn(id, "Run `git add a.txt` with the Bash tool. If it is denied, say so and stop.");
  return { id, meta: await s.close() };
}

/** Interrupts a long answer after the first text arrives; the process stays usable. */
async function interrupt() {
  const id = randomUUID();
  const s = new Session("interrupt", [...baseArgs("manual"), "--session-id", id], () => ({ behavior: "deny", message: "no tools" }));
  await s.initialize();
  const result = s.turn(id, "Write a 600-word story about a lighthouse. Do not use any tools.");
  await s.waitFor((e) => e.type === "stream_event" && e.event?.delta?.type === "text_delta", "first text delta");
  s.send({ type: "control_request", request_id: "int-1", request: { subtype: "interrupt" } });
  await result;
  await s.turn(id, "Reply with exactly the word: still-here");
  return { id, meta: await s.close() };
}

/** Plan mode: ExitPlanMode arrives as can_use_tool; allow it, then restore the working mode. */
async function plan() {
  const id = randomUUID();
  let s;
  s = new Session("plan", [...baseArgs("plan"), "--session-id", id], (req) => {
    if (req.tool_name === "ExitPlanMode") {
      setImmediate(() =>
        s.send({ type: "control_request", request_id: "mode-1", request: { subtype: "set_permission_mode", mode: "acceptEdits" } }),
      );
      return allow(req);
    }
    return allow(req);
  });
  await s.initialize();
  await s.turn(id, "Plan how to create notes.txt containing the word: plan. Keep the plan to one sentence, then present it. After approval, create the file.");
  return { id, meta: await s.close() };
}

/**
 * AskUserQuestion: does it arrive as can_use_tool, and does allowing it with an
 * `answers` map (question text -> chosen label, as the Agent SDK documents) give the
 * agent the answer? The agent repeats the answer, so the result shows whether it did.
 */
async function question() {
  const id = randomUUID();
  const s = new Session("question", [...baseArgs("manual"), "--session-id", id], (req) => {
    if (req.tool_name === "AskUserQuestion") {
      const answers = Object.fromEntries(
        (req.input?.questions ?? []).map((q) => [q.question, q.options?.at(-1)?.label ?? "blue"]),
      );
      console.log(`[question] answering ${JSON.stringify(answers)}`);
      return { behavior: "allow", updatedInput: { ...req.input, answers } };
    }
    return { behavior: "deny", message: "Only AskUserQuestion is allowed here." };
  });
  await s.initialize();
  await s.turn(
    id,
    "Use the AskUserQuestion tool to ask me which color I prefer, with the options red, green and blue. Then reply with exactly: You chose <color>.",
  );
  return { id, meta: await s.close() };
}

/** Resumes the basic session in a new process; the CLI should remember the earlier turn. */
async function resume(basicId) {
  const s = new Session("resume", [...baseArgs("manual"), "--resume", basicId], () => ({ behavior: "deny", message: "no tools" }));
  await s.initialize();
  await s.turn(basicId, "What single word did you reply with last time? Reply with just that word.");
  return { meta: await s.close() };
}

// --- Main ------------------------------------------------------------------

fs.mkdirSync(OUT_DIR, { recursive: true });
console.log(`CLI ${version}, repo ${repo}`);
const metaFile = path.join(OUT_DIR, "meta.json");
const previous = ONLY && fs.existsSync(metaFile) ? JSON.parse(fs.readFileSync(metaFile, "utf8")) : null;
// Older meta.json files have one top-level version; carry it onto the kept scenarios.
const kept = Object.fromEntries(
  Object.entries(previous?.scenarios ?? {}).map(([k, m]) => [k, { cli_version: previous.cli_version, ...m }]),
);
const meta = { scenarios: kept };
const recorded = {};
const run = async (name, fn) => {
  if (ONLY && !ONLY.has(name)) return null;
  const r = await fn();
  meta.scenarios[name] = recorded[name] = {
    cli_version: version,
    recorded: new Date().toISOString().slice(0, 10),
    ...r.meta,
  };
  return r;
};
try {
  // resume needs a basic session to resume, so --only resume records basic too.
  const b = await run("basic", basic) ?? (ONLY?.has("resume") ? await run("basic", basic) : null);
  await run("permissions", permissions);
  await run("interrupt", interrupt);
  await run("plan", plan);
  await run("question", question);
  if (b) await run("resume", () => resume(b.id));
} finally {
  fs.writeFileSync(metaFile, JSON.stringify(meta, null, 2) + "\n");
  const stale = Object.entries(meta.scenarios).filter(([, m]) => m.cli_version !== version);
  if (stale.length) console.warn(`Recorded with an older CLI: ${stale.map(([k]) => k).join(", ")}`);
  const total = Object.values(recorded).reduce((s, m) => s + m.cost, 0);
  console.log(`Total cost $${total.toFixed(4)}. Temp repo left at ${repo}`);
}
