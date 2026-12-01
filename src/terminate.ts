/**
 * "Terminate" in the taskbar's jump list and thumbnails: ends the processes
 * behind windows that do not close when asked (a hung program). The shell
 * names the windows by their `ext_foreign_toplevel_list` identifier over its
 * socket (peek.tsx, method `terminate`):
 *
 *   { "method": "terminate", "params": { "windows": ["<identifier>", ...] } }
 *
 * Each distinct process gets SIGTERM, so that it can save and quit. A process
 * that still owns an open window TERMINATE_GRACE_MS later gets SIGKILL.
 *
 * The config runtime has no call that sends a signal (no `Deno.kill`, no
 * `process.kill`, no op for it) and cannot read `/proc`, so a small `sh`
 * script sends the signals: it also reads `/proc/<pid>/exe`, which the
 * Xwayland check needs (see SIGNAL_SCRIPT).
 */

import { COMPOSITOR, createPoll, type WaylandWindow } from "shoji_wm";
import { windowByIdentifier } from "./highlight";

/** How long a process has to quit after SIGTERM before SIGKILL. */
const TERMINATE_GRACE_MS = 3000;

/**
 * Sends signal `$1` to each pid after it, but never to an X11 server: an X11
 * window can carry the pid of Xwayland or xwayland-satellite, and ending
 * either ends every X11 program. The names are matched on the executable's
 * base name, which also covers Nix's `.Xwayland-wrapped`. A pid the script
 * cannot read (another user's, gone) is not signalled either.
 */
const SIGNAL_SCRIPT = [
  "signal=$1",
  "shift",
  'for pid in "$@"; do',
  '  exe=$(readlink "/proc/$pid/exe") || continue',
  '  case "${exe##*/}" in',
  "    *[Xx]wayland*) ;;",
  '    *) kill -s "$signal" "$pid" ;;',
  "  esac",
  "done",
].join("\n");

/** The pids that must never be signalled, whatever window names them. */
function sparedPids(shellPid: number | null): Set<number> {
  const spared = new Set<number>();
  // The config runtime runs inside the compositor: its pid is the
  // compositor's, and ending it ends the session.
  const own = (globalThis as { Deno?: { pid?: number } }).Deno?.pid;
  if (typeof own === "number") {
    spared.add(own);
  }
  // The compositor's pid when the runtime is a process of its own.
  const wake = Number.parseInt(
    COMPOSITOR.env.get("SHOJI_RUNTIME_WAKE_PID") ?? "",
    10,
  );
  if (Number.isFinite(wake)) {
    spared.add(wake);
  }
  // The shell owns the Control Panel's and the dialogs' windows: ending it
  // for one of them would take the taskbar down with it.
  if (shellPid !== null) {
    spared.add(shellPid);
  }
  return spared;
}

/** The distinct processes behind `windows` that may be signalled. */
function pidsOf(
  windows: readonly WaylandWindow[],
  spared: ReadonlySet<number>,
): number[] {
  const pids = new Set<number>();
  for (const window of windows) {
    const pid = window.pid;
    // No pid: the client's credentials are unknown (an X11 window through
    // xwayland-satellite), so there is no process to name.
    if (pid === undefined || !Number.isInteger(pid)) {
      continue;
    }
    // 0 and negative pids name process groups for kill(2), and 1 is init.
    if (pid <= 1) {
      continue;
    }
    if (spared.has(pid)) {
      continue;
    }
    pids.add(pid);
  }
  return [...pids];
}

function send(signal: "TERM" | "KILL", pids: readonly number[]): void {
  if (pids.length === 0) {
    return;
  }
  COMPOSITOR.process.spawn({
    command: [
      "sh",
      "-c",
      SIGNAL_SCRIPT,
      "terminate",
      signal,
      ...pids.map(String),
    ],
  });
}

/**
 * Ends the processes of the windows the shell names. `openWindows` gives
 * the windows open now; it is called again for SIGKILL. Returns the pids
 * that got SIGTERM, for the shell's log.
 */
export function terminate(
  params: unknown,
  openWindows: () => WaylandWindow[],
): number[] {
  const request =
    typeof params === "object" && params !== null
      ? (params as { windows?: unknown; shell?: unknown })
      : {};
  const identifiers = Array.isArray(request.windows)
    ? request.windows.filter((id): id is string => typeof id === "string")
    : [];
  const shellPid =
    typeof request.shell === "number" && Number.isInteger(request.shell)
      ? request.shell
      : null;
  const spared = sparedPids(shellPid);
  const all = openWindows();
  const named = identifiers
    .map((id) => windowByIdentifier(id, all))
    .filter((window): window is WaylandWindow => window !== null);
  const pids = pidsOf(named, spared);
  send("TERM", pids);
  if (pids.length > 0) {
    // A wall-clock poll (no output): a frame-driven one would wait while the
    // screens sleep. A configuration reload cancels it, and the hung program
    // then keeps running until the user terminates it again.
    const poll = createPoll(
      TERMINATE_GRACE_MS,
      () => {
        poll.cancel();
        // Only a pid that still owns an open window: its client is still
        // connected, so the pid still names the same process, not one that
        // reused the number.
        const owners = new Set(pidsOf(openWindows(), spared));
        send(
          "KILL",
          pids.filter((pid) => owners.has(pid)),
        );
      },
      { output: () => undefined, dirty: "none" },
    );
  }
  return pids;
}
