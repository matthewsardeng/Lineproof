import type {
  CreateMomentRequest,
  CreateMomentResponse,
  DossierRequest,
  DossierResponse,
  IncidentsResponse,
  MomentsResponse,
  SnapshotResponse,
  StatusResponse,
  TimelineResponse,
  TimeWindow,
  VerifyResponse,
} from "../types/api";
import type { LineproofClient, StreamHandlers } from "./client";

const SNAPSHOT_EVENT_NAME = "lineproof://snapshot";

/** Minimal subset of Tauri v2's global IPC bridge exposed when `withGlobalTauri` is enabled. */
export interface TauriGlobalBridge {
  core: {
    invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T>;
  };
  event: {
    listen<T>(
      event: string,
      handler: (event: { payload: T }) => void,
    ): Promise<() => void>;
  };
}

interface TauriWindow extends Window {
  __TAURI__?: Partial<TauriGlobalBridge>;
}

function getTauriBridge(win?: Window): TauriGlobalBridge | null {
  const target = win ?? (typeof window !== "undefined" ? window : undefined);
  if (!target) {
    return null;
  }
  const candidate = (target as TauriWindow).__TAURI__;
  if (
    candidate?.core &&
    typeof candidate.core.invoke === "function" &&
    candidate.event &&
    typeof candidate.event.listen === "function"
  ) {
    return candidate as TauriGlobalBridge;
  }
  return null;
}

/** Returns true when executing inside a Tauri v2 WebView with IPC and event APIs available. */
export function isTauriRuntime(win?: Window): boolean {
  return getTauriBridge(win) !== null;
}

/** Best-effort toggle pausing or resuming the in-process desktop probe loop. */
export function setLocalProbingEnabled(enabled: boolean, bridge?: TauriGlobalBridge): void {
  const resolved = bridge ?? getTauriBridge();
  if (!resolved) {
    return;
  }
  void resolved.core.invoke("set_local_probing", { enabled }).catch(() => {
    // Ignore errors when switching nodes during teardown or outside the desktop host.
  });
}

function createAbortError(): DOMException {
  return new DOMException("The operation was aborted.", "AbortError");
}

function invokeWithAbort<T>(
  bridge: TauriGlobalBridge,
  cmd: string,
  args: Record<string, unknown> | undefined,
  signal?: AbortSignal,
): Promise<T> {
  if (signal?.aborted) {
    return Promise.reject(createAbortError());
  }
  if (!signal) {
    return bridge.core.invoke<T>(cmd, args);
  }
  return new Promise<T>((resolve, reject) => {
    const onAbort = () => {
      reject(createAbortError());
    };
    signal.addEventListener("abort", onAbort, { once: true });
    bridge.core.invoke<T>(cmd, args).then(
      (result) => {
        signal.removeEventListener("abort", onAbort);
        if (!signal.aborted) {
          resolve(result);
        }
      },
      (err: unknown) => {
        signal.removeEventListener("abort", onAbort);
        if (!signal.aborted) {
          reject(err);
        }
      },
    );
  });
}

/** Creates a `LineproofClient` backed by Tauri v2 IPC commands and event subscriptions. */
export function createTauriClient(bridge?: TauriGlobalBridge): LineproofClient {
  const resolved = bridge ?? getTauriBridge();
  if (!resolved) {
    throw new Error("Tauri IPC runtime is unavailable.");
  }

  return {
    getStatus: (signal?: AbortSignal) =>
      invokeWithAbort<StatusResponse>(resolved, "get_status", undefined, signal),
    getSnapshot: (signal?: AbortSignal) =>
      invokeWithAbort<SnapshotResponse>(resolved, "get_snapshot", undefined, signal),
    getTimeline: (window: TimeWindow, signal?: AbortSignal) =>
      invokeWithAbort<TimelineResponse>(resolved, "get_timeline", { window }, signal),
    getIncidents: (window: TimeWindow, signal?: AbortSignal) =>
      invokeWithAbort<IncidentsResponse>(resolved, "get_incidents", { window }, signal),
    getMoments: (window: TimeWindow, signal?: AbortSignal) =>
      invokeWithAbort<MomentsResponse>(resolved, "get_moments", { window }, signal),
    createMoment: (req: CreateMomentRequest, signal?: AbortSignal) =>
      invokeWithAbort<CreateMomentResponse>(resolved, "create_moment", { req }, signal),
    generateDossier: (req: DossierRequest, signal?: AbortSignal) =>
      invokeWithAbort<DossierResponse>(resolved, "generate_dossier", { req }, signal),
    verifyLedger: (signal?: AbortSignal) =>
      invokeWithAbort<VerifyResponse>(resolved, "verify_ledger", undefined, signal),
    subscribeSnapshots(handlers: StreamHandlers) {
      let disposed = false;
      let unlisten: (() => void) | null = null;

      handlers.onConnectionChange?.("connecting");

      void (async () => {
        try {
          const stop = await resolved.event.listen<SnapshotResponse>(
            SNAPSHOT_EVENT_NAME,
            (event) => {
              if (!disposed) {
                handlers.onSnapshot(event.payload);
              }
            },
          );
          if (disposed) {
            stop();
            return;
          }
          unlisten = stop;

          const initial = await resolved.core.invoke<SnapshotResponse>("get_snapshot");
          if (disposed) {
            return;
          }
          handlers.onConnectionChange?.("live");
          handlers.onSnapshot(initial);
        } catch (err) {
          if (disposed) {
            return;
          }
          handlers.onConnectionChange?.("offline");
          handlers.onError?.(
            err instanceof Error ? err : new Error("Failed to subscribe to desktop snapshots"),
          );
        }
      })();

      return () => {
        disposed = true;
        if (unlisten) {
          const stop = unlisten;
          unlisten = null;
          stop();
        }
      };
    },
  };
}
