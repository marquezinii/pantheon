// Public TypeScript declarations for `window.pantheon`, the SDK available to uploaded
// space HTML. The portable implementation is `pantheonSdkRuntimeSource.ts`; its
// test suite runs that source and checks it against these interfaces. No React or
// app dependencies, so app authors can copy this file into their own project.

import type {
  SpaceCapability,
  SpaceNavigationDisplay,
  SpacePendingInputItem,
  SpaceTicket,
  SpaceTicketStage,
  SpaceViewerSession,
  SpaceWireErrorCode,
} from "./spaceProtocol";

export type {
  SpaceCapability,
  SpaceErrorCode,
  SpaceNavigationDisplay,
  SpaceWireErrorCode,
} from "./spaceProtocol";

export type JsonValue =
  null | boolean | number | string | JsonValue[] | { [key: string]: JsonValue };

/** One stored record. `version` is opaque; pass it back unchanged as `ifVersion`. */
export interface PantheonDocument<T extends JsonValue = JsonValue> {
  id: string;
  value: T;
  version: string;
  createdAt: string;
  updatedAt: string;
  createdBy: string;
  updatedBy: string;
}

export interface PantheonDeletedDocument {
  id: string;
  version: string;
  deleted: true;
}

export interface PantheonListPage<T extends JsonValue = JsonValue> {
  items: PantheonDocument<T>[];
  /** Opaque cursor for the next page, or null at the end. Pages are not a consistent snapshot. */
  nextCursor: string | null;
}

export interface PantheonCallOptions {
  signal?: AbortSignal;
  /** Per-call deadline. Defaults to 15 s; clamped to 0.1–60 s. */
  timeoutMs?: number;
}

export interface PantheonMutationOptions extends PantheonCallOptions {
  /**
   * Stable key for one logical change. Reuse it to retry a change whose outcome is
   * unknown (for example after `DEADLINE_EXCEEDED`); the server returns the original
   * result instead of applying the change twice. Defaults to a fresh key per call.
   */
  idempotencyKey?: string;
}

export interface PantheonCreateOptions extends PantheonMutationOptions {
  /** Record ID to create; the server assigns one when omitted. */
  id?: string;
}

export interface PantheonConditionalOptions extends PantheonMutationOptions {
  /** Version the change is based on. The call fails with `CONFLICT` if the record moved on. */
  ifVersion: string;
}

export type PantheonWatchStatus = "loading" | "live" | "reconnecting" | "stale";

export interface PantheonWatchSnapshot<T extends JsonValue = JsonValue> {
  status: PantheonWatchStatus;
  /** Last successfully read first page; kept while reconnecting or stale. */
  items: PantheonDocument<T>[];
  nextCursor: string | null;
  /** Time of the last successful read (ISO 8601), or null before the first one. */
  updatedAt: string | null;
  error: PantheonError | null;
  /**
   * True on a first snapshot built from the page an earlier load of this app read: `status` is
   * `live` and `updatedAt` is when that page was read. A fresh read is already running and
   * replaces it. Do not create or change records because something is missing from it.
   */
  cached?: boolean;
}

export interface PantheonWatchOptions {
  /** Poll interval; at least 1000 ms. Defaults to 2000 ms. */
  intervalMs?: number;
  /** Page size of the watched first page. Defaults to 100, the maximum. */
  limit?: number;
}

export interface PantheonDisposable {
  dispose: () => void;
}

export interface PantheonCollection<T extends JsonValue = JsonValue> {
  readonly name: string;
  get: (id: string, options?: PantheonCallOptions) => Promise<PantheonDocument<T> | null>;
  list: (
    page?: {
      limit?: number;
      /** Opaque page cursor; `null` (or omitted) loads the first page, so `nextCursor` can be passed back directly. */
      cursor?: string | null;
    },
    options?: PantheonCallOptions,
  ) => Promise<PantheonListPage<T>>;
  create: (value: T, options?: PantheonCreateOptions) => Promise<PantheonDocument<T>>;
  /** Replaces the whole value; this is not a merge. */
  replace: (
    id: string,
    value: T,
    options: PantheonConditionalOptions,
  ) => Promise<PantheonDocument<T>>;
  delete: (id: string, options: PantheonConditionalOptions) => Promise<PantheonDeletedDocument>;
  /**
   * Re-reads the first page when its collection changes, at least every five minutes, and calls `listener` with each
   * snapshot (`intervalMs` is the polling cadence on hosts without change checks), starting with
   * `loading`, or with a `live` one marked `cached` when an earlier load read this page:
   * `collection.watch((snapshot) => render(snapshot.items), { intervalMs: 2000 })`.
   * It is not an async iterator.
   */
  watch: (
    listener: (snapshot: PantheonWatchSnapshot<T>) => void,
    options?: PantheonWatchOptions,
  ) => PantheonDisposable;
}

export interface PantheonClientContext {
  app: { id: string; name: string };
  revisionId: string;
  /**
   * `id` is opaque and stable within this space, and is what records' `createdBy` and
   * `updatedBy` hold for the viewer, so `record.createdBy === context.viewer.id` tells the
   * viewer's own. `displayName` is a real name, or `null` when the server has none; never a
   * login or email.
   */
  viewer: { id: string; displayName: string | null };
  /**
   * `writeData` changes shared records; `writeOwnData` changes the viewer's own records of
   * per-viewer collections, which Can view is enough for. Older hosts omit `writeOwnData`.
   */
  permissions: { writeData: boolean; writeOwnData?: boolean; publish: boolean };
  /**
   * True in a template preview, where data lives in memory, nothing is saved and actions are off.
   * Show sample content and skip sign-in, saving and access notices there.
   */
  preview: boolean;
}

/**
 * One of the viewer's sessions waiting for their answer: a question or a permission approval.
 * Only which session and what kind; the question, its options and the answer stay in Pantheon.
 */
export type PantheonPendingInput = Readonly<SpacePendingInputItem>;

/** One of the viewer's own sessions, newest first in `list`. */
export type PantheonSessionItem = Readonly<SpaceViewerSession>;

export interface PantheonSessionListPage {
  items: PantheonSessionItem[];
  /** Pass as `after` to read the next page, or null at the end. */
  nextCursor: string | null;
}

/**
 * One of a Factory project's tickets, with the overview's fields only. `ownerKey` equals another
 * ticket's of the same project only when both have the same owner; keys from two projects say
 * nothing about each other. It lasts until the space reloads, so do not store it in records.
 */
export type PantheonTicketItem = Readonly<SpaceTicket>;

/** One stage of the bound project's board. */
export type PantheonTicketStage = Readonly<SpaceTicketStage>;

export interface PantheonTicketSummary {
  stages: PantheonTicketStage[];
}

export interface PantheonTicketListPage {
  items: PantheonTicketItem[];
  /** Pass as `cursor` to read the next page, or null at the end. */
  nextCursor: string | null;
}

export interface PantheonPendingInputChipOptions {
  /** Label shown when live pending state has not reported a kind for this session. Default: "Needs response". */
  label?: string;
  /**
   * Keep the chip visible without subscribing to live pending state (clicking asks Pantheon for
   * access and opens the answer popover; the chip keeps `label` unless a live listener is active).
   * Default: false.
   */
  alwaysShow?: boolean;
  /** Called when clicking the chip fails to open the answer UI (for example permission denied). */
  onError?: (error: PantheonError) => void;
  /** Called when the answer UI opened from the chip closes. */
  onClose?: (result: { answered: boolean }) => void;
}

export interface PantheonProjectTickets {
  /** The project's stages with how many tickets each holds. A count the server capped has `more` set. */
  summary: (options?: PantheonCallOptions) => Promise<PantheonTicketSummary>;
  /** Newest first. `limit` is 1–50 (default 20); pass `nextCursor` as `cursor` for the next page. */
  list: (
    params?: { stageId?: string; limit?: number; cursor?: string },
    options?: PantheonCallOptions,
  ) => Promise<PantheonTicketListPage>;
}

export interface PantheonTickets {
  /** False unless the space is the Home of a Factory project and the viewer's revision has `tickets.read`. */
  readonly canRead: boolean;
  /** False unless the viewer's revision has `tickets.read` and the host can read a project the space names. */
  readonly canReadProjects: boolean;
  /** The project's stages with how many tickets each holds. A count the server capped has `more` set. */
  summary: (options?: PantheonCallOptions) => Promise<PantheonTicketSummary>;
  /** Newest first. `limit` is 1–50 (default 20); pass `nextCursor` as `cursor` for the next page. */
  list: (
    params?: { stageId?: string; limit?: number; cursor?: string },
    options?: PantheonCallOptions,
  ) => Promise<PantheonTicketListPage>;
  /** Reads the tickets of the project with this ID. Throws synchronously for an invalid ID. */
  forProject: (projectId: string) => PantheonProjectTickets;
}

export interface PantheonSessions {
  /** False until the host grants `sessions.read` for this revision; calls then fail with `UNSUPPORTED`. */
  readonly canList: boolean;
  /** Newest first. `limit` is 1–100 (default 50); pass `nextCursor` as `after` for the next page. */
  list: (
    params?: { limit?: number; after?: string },
    options?: PantheonCallOptions,
  ) => Promise<PantheonSessionListPage>;
  /** The viewer's sessions waiting for their answer, the same ones the Inbox lists. */
  pendingInput: (options?: PantheonCallOptions) => Promise<{ items: PantheonPendingInput[] }>;
  /**
   * Calls `listener` with the sessions waiting for the viewer's answer, now and whenever that
   * changes, including answers given in the session or the Inbox. `onError` hears a failed start
   * (for example `PERMISSION_DENIED` when the viewer did not let the space see their sessions, or
   * `DEADLINE_EXCEEDED` when they took longer to decide); nothing retries it, so call
   * `onPendingInputChange` again to try again. Returns a function that stops the calls.
   * `change.answeredSessionIds` names the sessions, among those the previous call listed, that the
   * viewer answered (the sidebar confirmed it). A session that stopped waiting for another reason,
   * such as scrolling out of the loaded window, is not named: its request may still be open.
   */
  onPendingInputChange: (
    listener: (
      items: readonly PantheonPendingInput[],
      change: { readonly answeredSessionIds: readonly string[] },
    ) => void,
    onError?: (error: PantheonError) => void,
  ) => () => void;
  /**
   * Shows the session's own answer UI beside `anchor`, after a click in the space. Pantheon draws
   * it and takes the answer; the space never sees what was asked or answered. Resolves when it
   * closes: `answered` is true once the session no longer waits for the viewer.
   */
  showPendingInput: (
    sessionId: string,
    options: { anchor: Element } & PantheonCallOptions,
  ) => Promise<{ answered: boolean }>;
  /**
   * Returns a host-styled clickable chip for a session waiting on the viewer. Clicking it opens
   * Pantheon's answer UI beside the chip. When `alwaysShow` is false (default), it follows live
   * pending state and hides itself whenever the session is not waiting.
   */
  pendingInputChip: (
    sessionId: string,
    options?: PantheonPendingInputChipOptions,
  ) => HTMLButtonElement;
}

/** Opens Pantheon pages in a new tab. Each call must follow a click inside the app. */
/**
 * Where a page opens: `tab` (default) a new browser tab; `panel` a pane beside this app, which
 * keeps running; `page` this tab in place of the app, with Back returning to it.
 */
export type PantheonNavigationDisplay = SpaceNavigationDisplay;

export interface PantheonNavigation {
  /**
   * Opens New session with `prompt` filled in. The viewer chooses where it runs and starts it;
   * Pantheon appends how the session can reach this app's shared records. With `panel`, the
   * pane shows the session once the viewer starts it.
   */
  newSession: (
    params?: { prompt?: string; display?: PantheonNavigationDisplay },
    options?: PantheonCallOptions,
  ) => Promise<{ opened: true }>;
  /**
   * Opens a session. A viewer without access to it sees Pantheon's usual message. In a `panel`
   * the space shows beside that session; its actions still go to the viewer's space session.
   */
  openSession: (
    sessionId: string,
    options?: PantheonCallOptions & { display?: PantheonNavigationDisplay },
  ) => Promise<{ opened: true }>;
  /**
   * Opens Automations with the create dialog filled in. `schedule` is an RRULE, for example
   * `FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;BYHOUR=9;BYMINUTE=0`.
   * The viewer picks where it runs and saves it; Pantheon appends the same note as for sessions.
   * Automations open in a `tab` (default) or the `page`, not a panel.
   */
  newAutomation: (
    params: { name: string; prompt: string; schedule?: string; display?: "tab" | "page" },
    options?: PantheonCallOptions,
  ) => Promise<{ opened: true }>;
  /**
   * Opens an external `https:` URL in a new browser tab (`noopener,noreferrer`) after a click
   * inside the app. Non-`https:` schemes, relative URLs, and URLs with credentials are refused.
   */
  openUrl: (url: string, options?: PantheonCallOptions) => Promise<{ opened: true }>;
}

/**
 * What `agent.request` resolves with. Follow the action with `receipt.watch(listener)`, the same
 * as `client.agent.watch(listener, { actionIds: [receipt.actionId] })`.
 */
export interface PantheonActionReceipt {
  /** The action's entry in the space's ledger. */
  actionId: string;
  /** The same as `actionId`. */
  id: string;
  /**
   * `sent` to the viewer's space session, `starting` while they start one beside the space, or
   * `merged` when the same action with the same params was still open: `actionId` is that one.
   */
  delivery: "sent" | "starting" | "merged";
  /** Follows this action; see `PantheonAgent.watch`. */
  watch: (
    listener: (snapshot: PantheonActionWatchSnapshot) => void,
    options?: { intervalMs?: number },
  ) => PantheonActionWatch;
}

/**
 * How far an action has got. Pantheon derives `status` from the sessions doing the work (their
 * live status, runner liveness, pending approvals and errors), not from what the agent reports,
 * so an action never stays running after its sessions stop:
 * - `pending`: requested, not delivered to the space session yet (the viewer has not started it).
 * - `queued`: delivered; the space session is busy with an earlier action or has not started.
 * - `running`, or `needs_input` when a session doing the work waits for the viewer.
 * - `done`, `failed`, `cancelled`: how the agent reported it ended.
 * - `finished_unreported`: its sessions stopped without the agent reporting how it went.
 * - `interrupted`: a session failed, went offline or never started it; `reason` says which.
 * - `not_found`. Handle unknown statuses as finished.
 * A sent or merged receipt makes an older `pending` read appear `queued` for a bounded time
 * after the receipt.
 */
export interface PantheonActionProgress {
  id: string;
  status: string;
  reason: string | null;
  action: string | null;
  params: { [key: string]: JsonValue } | null;
  /** The agent's Markdown summary, if it wrote one. */
  summary: string | null;
  /** The session the agent recorded as doing the work. */
  sessionId: string | null;
  /** The sessions the status was derived from. */
  sessionIds: string[];
  /** When it was requested (ISO 8601), or null when the host does not say. */
  requestedAt: string | null;
}

/**
 * One report of `agent.watch`. `status` is the watch's own state, not an action's: read each
 * action's status from `items` (or `action`).
 */
export interface PantheonActionWatchSnapshot {
  /** `loading` before the first read or a post-creation refresh, then `live`; `reconnecting` or `stale` after failed reads. */
  status: PantheonWatchStatus;
  /** One entry per watched action (or the viewer's recent actions when none were given). */
  items: PantheonActionProgress[];
  /** When exactly one action is watched: its entry, or null until it is read. Otherwise null. */
  action: PantheonActionProgress | null;
  /** Time of the last successful read (ISO 8601), or null before the first one. */
  updatedAt: string | null;
  error: PantheonError | null;
}

export interface PantheonActionWatch extends PantheonDisposable {
  /** Reads progress again now, for example right after `agent.request`. */
  refresh: () => void;
}

export interface PantheonAgent {
  /**
   * Asks the viewer's space session (one per viewer and space, shown beside it) to carry out
   * one of the space's declared actions. Needs a click inside the app and edit access to the
   * space (`PERMISSION_DENIED` otherwise). The session records progress in the space's
   * action ledger and, as the action's description says, in the space's records.
   * `idempotencyKey` names one logical request: after an unknown outcome (a timeout), asking
   * again with it, or with the error's `operationId`, returns the first receipt, even once that
   * action finished, instead of running it again.
   */
  request: (
    action: string,
    params?: { [key: string]: JsonValue },
    options?: PantheonMutationOptions,
  ) => Promise<PantheonActionReceipt>;
  /** Progress of up to 20 actions, or of the viewer's recent actions (at most 10) when none are given. */
  progress: (
    actionIds?: string[],
    options?: PantheonCallOptions,
  ) => Promise<{ items: PantheonActionProgress[] }>;
  /**
   * Polls progress every `intervalMs` (default 3000) while an action is open. While none is, it
   * waits at least 30 seconds between polls, or `intervalMs` if that is longer. A request this page
   * queues makes each watch without `actionIds` poll at once, then at `intervalMs` for a minute; an
   * action started elsewhere shows at the next idle poll. Calls `listener` with each snapshot,
   * starting with `loading`. It is not an async iterator. Without `actionIds` it follows the
   * viewer's recent actions, so a reloaded space shows them again. Example:
   *
   *     const receipt = await client.agent.request("refresh", {});
   *     const watch = client.agent.watch((snapshot) => {
   *       const progress = snapshot.action; // or snapshot.items[0]
   *       if (progress && !["pending", "queued", "running", "needs_input"].includes(progress.status)) {
   *         watch.dispose(); // done, failed, cancelled, finished_unreported or interrupted
   *       }
   *     }, { actionIds: [receipt.actionId] });
   *
   * One action can also be named directly: `watch(actionId, listener)`,
   * `watch(listener, actionId)`, `watch(receipt, listener)` or `watch(listener, { actionId })`.
   */
  watch: PantheonWatch;
  /**
   * Whether the viewer's space session is being created now: from their Create session until
   * that session has the requests made before it. Meanwhile requests are refused with
   * `UNAVAILABLE`, and the SDK holds clicks on controls marked `data-pantheon-requires="action"`
   * and marks the page root `data-pantheon-session-starting`. Show those controls as waiting,
   * for example "Starting session…". Once creation ends, active action watches refresh before
   * this becomes false; a failed refresh also releases it.
   */
  starting: () => boolean;
  /** Calls `listener` with `starting()` each time it changes. Returns an unsubscribe. */
  onStarting: (listener: (starting: boolean) => void) => () => void;
}

type PantheonWatchListener = (snapshot: PantheonActionWatchSnapshot) => void;

/** The forms `agent.watch` takes. */
export interface PantheonWatch {
  (
    listener: PantheonWatchListener,
    options?: { actionIds?: string[]; actionId?: string; intervalMs?: number },
  ): PantheonActionWatch;
  (actionId: string, listener: PantheonWatchListener): PantheonActionWatch;
  (listener: PantheonWatchListener, actionId: string): PantheonActionWatch;
  (receipt: PantheonActionReceipt, listener: PantheonWatchListener): PantheonActionWatch;
}

/**
 * What a control needs: `write` changes records (edit access to the space's data and the
 * `data.write` capability), `action` runs a declared action (Can edit access to the space).
 * Mark such controls with `data-pantheon-requires="write"` or `"action"` (space-separated for
 * both): for a viewer without that access the SDK disables them (read-only for text fields, so
 * their text stays selectable), sets `aria-disabled` and `data-pantheon-blocked`, shows the reason
 * as their tooltip, and keeps them that way even if the page re-enables them.
 */
export type PantheonRequirement = "write" | "own-write" | "action";

export interface PantheonClient {
  readonly context: PantheonClientContext;
  readonly capabilities: readonly SpaceCapability[];
  hasCapability: (capability: SpaceCapability) => boolean;
  /** Whether this viewer may do what `requirement` needs. */
  can: (requirement: PantheonRequirement) => boolean;
  data: {
    collection: <T extends JsonValue = JsonValue>(name: string) => PantheonCollection<T>;
  };
  tickets: PantheonTickets;
  sessions: PantheonSessions;
  navigation: PantheonNavigation;
  agent: PantheonAgent;
  ui: {
    readonly colorScheme: "light" | "dark";
    /** Why this viewer can't do what `requirement` needs, for the page's own messages; null when they can. */
    blockedReason: (requirement: PantheonRequirement) => string | null;
    /** False while Pantheon keeps the page off screen or its tab is hidden. Absent on older hosts. */
    readonly visible: boolean;
    /** Calls `listener(visible)` when that changes, never for a repeat. Returns an unsubscribe function. */
    onVisibilityChange: (listener: (visible: boolean) => void) => () => void;
  };
  /** Rejects outstanding calls with `DISPOSED`, stops watches, and closes the port. */
  dispose: () => void;
}

export interface PantheonError extends Error {
  readonly name: "PantheonError";
  /** One of `SpaceErrorCode`, or a newer server code; handle unknown codes as a generic failure. */
  readonly code: SpaceWireErrorCode;
  /** True only for failures where repeating the same call is safe. Mutations are never marked retryable. */
  readonly retryable: boolean;
  /** For mutations: the idempotency key to pass back when retrying an unknown outcome. */
  readonly operationId?: string;
  /** The server's request ID, for logs and support; keep it out of messages shown to people. */
  readonly requestId?: string;
}

export interface PantheonSdk {
  readonly version: 1;
  /** Resolves once the Pantheon host has sent this frame's context. Repeated calls share one client. */
  connect: (options?: { timeoutMs?: number }) => Promise<PantheonClient>;
  isPantheonError: (error: unknown) => error is PantheonError;
}
