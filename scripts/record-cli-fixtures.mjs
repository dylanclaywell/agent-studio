// Records real Claude Code stream-json sessions as test fixtures for the session
// controller. Run when the CLI version changes, then diff the fixtures.
//
//   node scripts/record-cli-fixtures.mjs [path-to-claude]
//
// Spends a small amount of money (uses haiku, capped by --max-budget-usd). Every
// session runs in a throwaway git repository in the temp directory. User settings
// are not loaded (--setting-sources project,local), so personal hooks and plugins
// stay out of the fixtures. Paths, user name and email addresses are scrubbed.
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

const CLAUDE = process.argv[2] ?? path.join(os.homedir(), ".local", "bin", "claude.exe");
const OUT_DIR = path.resolve(import.meta.dirname, "..", "src-tauri", "tests", "fixtures", "cli");
const TURN_TIMEOUT_MS = 180_000;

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
    for (const variant of new Set([raw, raw.replaceAll("\\", "/"), raw.replaceAll("\\", "\\\\")])) {
      rules.push([new RegExp(esc(variant), "gi"), label]);
    }
  }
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
    fs.writeFileSync(path.join(OUT_DIR, `${this.name}.stdout.jsonl`), this.out.map(scrub).join("\n") + "\n");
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
const meta = { cli_version: version, recorded: new Date().toISOString().slice(0, 10), scenarios: {} };
try {
  const b = await basic();
  meta.scenarios.basic = b.meta;
  meta.scenarios.permissions = (await permissions()).meta;
  meta.scenarios.interrupt = (await interrupt()).meta;
  meta.scenarios.plan = (await plan()).meta;
  meta.scenarios.resume = (await resume(b.id)).meta;
} finally {
  fs.writeFileSync(path.join(OUT_DIR, "meta.json"), JSON.stringify(meta, null, 2) + "\n");
  const total = Object.values(meta.scenarios).reduce((s, m) => s + m.cost, 0);
  console.log(`Total cost $${total.toFixed(4)}. Temp repo left at ${repo}`);
}
