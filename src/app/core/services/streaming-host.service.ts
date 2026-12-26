import { Injectable, OnDestroy, computed, inject, signal } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { SocketUnsubscribe } from "@raymondfox/ts-toolbox/socket/browser";
import {
  DEFAULT_COLINK_CONFIG,
  INITIAL_STREAMING_STATS,
  type CaptureTarget,
  type CoLinkConfig,
  type StreamingStats,
  type WebRtcSignalEvent,
} from "../models/streaming.models";
import type {
  IceServerEntry,
  IceServersResponse,
  TurnQuotaStatus,
} from "../models/session.models";
import { SignalingSocketService } from "../../services/signaling-socket.service";
import { LogStoreService } from "./log-store.service";

const FALLBACK_STUN_SERVERS: IceServerEntry[] = [
  {
    urls: ["stun:stun.cloudflare.com:3478", "stun:stun.l.google.com:19302"],
  },
];

function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

@Injectable({ providedIn: "root" })
export class StreamingHostService implements OnDestroy {
  private readonly signaling = inject(SignalingSocketService);
  private readonly logs = inject(LogStoreService);

  private unlistenStats: UnlistenFn | null = null;
  private unlistenSignal: UnlistenFn | null = null;
  private wsSignalUnsub: SocketUnsubscribe | null = null;
  private initialized = false;
  private activeSessionId: string | null = null;

  readonly config = signal<CoLinkConfig>({ ...DEFAULT_COLINK_CONFIG });
  readonly targets = signal<CaptureTarget[]>([]);
  readonly selectedTargetId = signal<string>("monitor:1");
  readonly stats = signal<StreamingStats>({ ...INITIAL_STREAMING_STATS });
  readonly turnQuota = signal<TurnQuotaStatus | null>(null);
  readonly busy = signal<boolean>(false);
  readonly lastError = signal<string | null>(null);

  readonly selectedTarget = computed(() =>
    this.targets().find((t) => t.id === this.selectedTargetId()) ?? null,
  );

  async initialize(): Promise<void> {
    if (this.initialized || !hasTauriRuntime()) {
      return;
    }
    this.initialized = true;

    try {
      const loaded = await invoke<CoLinkConfig>("config_load");
      this.config.set(loaded);
    } catch {}

    try {
      this.unlistenStats = await listen<StreamingStats>(
        "colink://stream-stats",
        (event) => {
          this.stats.set(event.payload);
        },
      );
      this.unlistenSignal = await listen<WebRtcSignalEvent>(
        "colink://webrtc-signal",
        (event) => {
          if (!this.activeSessionId) {
            return;
          }
          this.signaling.sendEvent("webrtc:signal", {
            sessionId: this.activeSessionId,
            signalType: event.payload.signalType,
            payload: event.payload.payload,
          });
        },
      );
    } catch (error) {
      this.logs.add("STREAMING", "WARN", `Falha ao registrar listeners WebRTC: ${String(error)}`);
    }

    await this.refreshTargets();
  }

  async refreshTargets(): Promise<void> {
    if (!hasTauriRuntime()) {
      return;
    }
    try {
      const list = await invoke<CaptureTarget[]>("capture_list_targets");
      this.targets.set(list);
      if (
        list.length > 0 &&
        !list.some((t) => t.id === this.selectedTargetId())
      ) {
        const gameWindow = list.find(
          (t) =>
            t.kind === "window" &&
            t.title.toLowerCase().includes("cult of the lamb"),
        );
        const primaryMonitor = list.find((t) => t.kind === "monitor" && t.isPrimary);
        this.selectedTargetId.set(
          gameWindow?.id ?? primaryMonitor?.id ?? list[0].id,
        );
      }
    } catch (error) {
      this.logs.add("STREAMING", "WARN", `Falha ao listar janelas/monitores: ${String(error)}`);
    }
  }

  async updateConfig(patch: Partial<CoLinkConfig>): Promise<void> {
    const next: CoLinkConfig = { ...this.config(), ...patch };
    this.config.set(next);
    if (!hasTauriRuntime()) {
      return;
    }
    try {
      const saved = await invoke<CoLinkConfig>("config_save", { config: next });
      this.config.set(saved);
    } catch (error) {
      this.logs.add("STREAMING", "WARN", `Falha ao salvar config: ${String(error)}`);
    }
  }

  bindSignaling(sessionId: string): void {
    this.activeSessionId = sessionId;
    this.wsSignalUnsub?.();
    this.wsSignalUnsub = this.signaling.on<{
      sessionId: string;
      fromRole: string;
      signalType: "offer" | "answer" | "ice-candidate";
      payload: unknown;
    }>("webrtc:signal", (msg) => {
      if (msg.sessionId !== this.activeSessionId || !hasTauriRuntime()) {
        return;
      }
      void invoke("stream_handle_remote_signal", {
        signalType: msg.signalType,
        payload: msg.payload,
      }).catch((err) => {
        this.logs.add("STREAMING", "ERROR", `Erro no sinal remoto WebRTC: ${String(err)}`);
      });
    });
  }

  unbindSignaling(): void {
    this.wsSignalUnsub?.();
    this.wsSignalUnsub = null;
    this.activeSessionId = null;
  }

  async startStreaming(sessionId: string): Promise<boolean> {
    if (!hasTauriRuntime()) {
      this.logs.add("STREAMING", "WARN", "Streaming nativo disponivel apenas no app Tauri.");
      return false;
    }

    this.busy.set(true);
    this.lastError.set(null);
    this.bindSignaling(sessionId);

    const cfg = this.config();
    let iceServers: IceServerEntry[] = FALLBACK_STUN_SERVERS;
    try {
      const iceRes = await this.signaling.request<IceServersResponse>(
        "webrtc:get-ice-servers",
        { sessionId },
        6000,
      );
      if (iceRes?.iceServers?.length) {
        iceServers = iceRes.iceServers;
      }
      if (iceRes?.quota) {
        this.turnQuota.set(iceRes.quota);
      }
      if (!iceRes?.turnActive && iceRes?.fallbackReason) {
        this.logs.add(
          "NETWORK",
          "WARN",
          `TURN indisponivel (${iceRes.fallbackReason}) — iniciando somente com STUN gratuito.`,
        );
      }
    } catch (err) {
      this.logs.add(
        "NETWORK",
        "WARN",
        `Falha ao obter ICE servers da API (usando STUN padrao): ${String(err)}`,
      );
    }

    try {
      const stats = await invoke<StreamingStats>("stream_start", {
        options: {
          targetId: this.selectedTargetId(),
          resolution: cfg.resolution,
          fps: cfg.fps,
          bitrateMbps: cfg.bitrateMbps,
          audioEnabled: cfg.audioEnabled,
          captureCursor: cfg.captureCursor,
          iceServers,
        },
      });
      this.stats.set(stats);
      return true;
    } catch (error) {
      const msg = String(error);
      this.lastError.set(msg);
      this.logs.add("STREAMING", "ERROR", `Falha ao iniciar streaming: ${msg}`);
      return false;
    } finally {
      this.busy.set(false);
    }
  }

  async stopStreaming(): Promise<void> {
    if (!hasTauriRuntime()) {
      this.stats.set({ ...INITIAL_STREAMING_STATS });
      return;
    }
    this.busy.set(true);
    try {
      const stats = await invoke<StreamingStats>("stream_stop");
      this.stats.set(stats);
    } catch (error) {
      this.logs.add("STREAMING", "WARN", `Erro ao parar streaming: ${String(error)}`);
    } finally {
      this.busy.set(false);
    }
  }

  ngOnDestroy(): void {
    this.unbindSignaling();
    this.unlistenStats?.();
    this.unlistenSignal?.();
  }
}
