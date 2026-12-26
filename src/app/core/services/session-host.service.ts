import { Injectable, OnDestroy, computed, inject, signal } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";
import type { SocketUnsubscribe } from "@raymondfox/ts-toolbox/socket/browser";
import type {
  ApiHealthResponse,
  NetworkStatus,
  PublicSessionView,
  TurnQuotaStatus,
} from "../models/session.models";
import { SignalingSocketService } from "../../services/signaling-socket.service";
import { GamepadBridgeService } from "./gamepad-bridge.service";
import { LogStoreService } from "./log-store.service";
import { StreamingHostService } from "./streaming-host.service";

function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function httpToWsUrl(baseUrl: string, wsPath: string): string {
  const trimmed = baseUrl.replace(/\/+$/, "");
  if (trimmed.startsWith("https://")) {
    return `${trimmed.replace("https://", "wss://")}${wsPath}`;
  }
  return `${trimmed.replace("http://", "ws://")}${wsPath}`;
}

@Injectable({ providedIn: "root" })
export class SessionHostService implements OnDestroy {
  private readonly signaling = inject(SignalingSocketService);
  private readonly gamepad = inject(GamepadBridgeService);
  private readonly streaming = inject(StreamingHostService);
  private readonly logs = inject(LogStoreService);

  private unsubs: SocketUnsubscribe[] = [];
  private hostToken: string | null = null;
  private initialized = false;

  readonly apiBaseUrl = signal<string>("http://127.0.0.1:3840");
  readonly publicBaseUrl = signal<string>("http://127.0.0.1:3840");
  readonly apiHealth = signal<ApiHealthResponse | null>(null);
  readonly apiReachable = signal<boolean>(false);
  readonly networkStatus = signal<NetworkStatus | null>(null);

  readonly session = signal<PublicSessionView | null>(null);
  readonly busy = signal<boolean>(false);
  readonly lastError = signal<string | null>(null);
  readonly autoStartStreaming = signal<boolean>(true);

  readonly socketState = this.signaling.state;
  readonly hasActiveSession = computed(() => {
    const s = this.session();
    return s !== null && s.status !== "closed";
  });

  readonly formattedInviteCode = computed(() => {
    const code = this.session()?.inviteCode ?? "";
    return code.length === 8 ? `${code.slice(0, 4)}-${code.slice(4)}` : code;
  });

  readonly inviteUrl = computed(() => {
    const code = this.session()?.inviteCode;
    if (!code) {
      return "";
    }
    const base = this.publicBaseUrl().replace(/\/+$/, "");
    return `${base}/?invite=${code}`;
  });

  async initialize(): Promise<void> {
    if (this.initialized) {
      return;
    }
    this.initialized = true;
    await this.streaming.initialize();
    await this.refreshNetworkStatus();
    await this.checkApiHealth();
  }

  async refreshNetworkStatus(): Promise<NetworkStatus | null> {
    if (!hasTauriRuntime()) {
      return null;
    }
    try {
      const status = await invoke<NetworkStatus>("network_status");
      this.networkStatus.set(status);
      if (status.suggestedHttpsUrl) {
        this.publicBaseUrl.set(status.suggestedHttpsUrl);
      } else if (status.suggestedLanUrl) {
        this.publicBaseUrl.set(status.suggestedLanUrl);
      }
      return status;
    } catch (error) {
      this.logs.add("NETWORK", "WARN", `Falha ao consultar Tailscale: ${String(error)}`);
      return null;
    }
  }

  async checkApiHealth(): Promise<boolean> {
    const url = `${this.apiBaseUrl().replace(/\/+$/, "")}/api/health`;
    try {
      const res = await fetch(url);
      if (!res.ok) {
        throw new Error(`HTTP ${res.status}`);
      }
      const data = (await res.json()) as ApiHealthResponse;
      this.apiHealth.set(data);
      if (data.turnQuota) {
        this.streaming.turnQuota.set(data.turnQuota);
      }
      this.apiReachable.set(true);
      this.lastError.set(null);
      this.logs.add("NETWORK", "SUCCESS", `coolink-api acessivel em ${this.apiBaseUrl()}.`, {
        wsPath: data.wsPath,
        activeSessions: data.activeSessions,
      });
      return true;
    } catch (error) {
      this.apiReachable.set(false);
      this.apiHealth.set(null);
      const msg = `coolink-api indisponivel em ${this.apiBaseUrl()}: ${String(error)}`;
      this.logs.add("NETWORK", "WARN", msg);
      return false;
    }
  }

  async createSession(input: {
    hostName: string;
    gameTitle: string;
    invitationTtlSeconds: number;
  }): Promise<boolean> {
    this.busy.set(true);
    this.lastError.set(null);

    try {
      const apiUrl = this.apiBaseUrl().replace(/\/+$/, "");
      const res = await fetch(`${apiUrl}/api/sessions`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(input),
      });

      const body = (await res.json()) as {
        session?: PublicSessionView;
        hostToken?: string;
        error?: { message?: string };
      };

      if (!res.ok || !body.session || !body.hostToken) {
        throw new Error(body.error?.message ?? `Erro HTTP ${res.status}`);
      }

      this.hostToken = body.hostToken;
      this.session.set(body.session);
      this.apiReachable.set(true);

      const wsPath = this.apiHealth()?.wsPath ?? "/ws";
      const wsUrl = httpToWsUrl(apiUrl, wsPath);

      await this.signaling.connectAndWait({
        url: wsUrl,
        reconnect: true,
        onReconnect: (attempt) => {
          this.logs.add("NETWORK", "WARN", `Reconectando sinalizacao (tentativa ${attempt})...`);
        },
        onOpen: () => {
          if (this.session() && this.hostToken) {
            void this.registerHostOnSocket(this.session()!.sessionId, this.hostToken);
          }
        },
      });

      this.bindSocketListeners();
      this.streaming.bindSignaling(body.session.sessionId);
      await this.registerHostOnSocket(body.session.sessionId, body.hostToken);

      this.logs.add(
        "NETWORK",
        "SUCCESS",
        `Sessao criada! Convite: ${body.session.inviteCode}`,
        { sessionId: body.session.sessionId, gameTitle: body.session.gameTitle },
      );
      return true;
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      this.lastError.set(msg);
      this.logs.add("NETWORK", "ERROR", `Erro ao criar sessao: ${msg}`);
      this.cleanupSocket();
      return false;
    } finally {
      this.busy.set(false);
    }
  }

  async decideGuest(
    decision: "approve" | "reject",
    reason?: string,
  ): Promise<void> {
    const current = this.session();
    const pending = current?.pendingGuest;
    if (!current || !pending || !this.hostToken) {
      return;
    }

    this.busy.set(true);
    this.lastError.set(null);

    try {
      const apiUrl = this.apiBaseUrl().replace(/\/+$/, "");
      const res = await fetch(
        `${apiUrl}/api/sessions/${encodeURIComponent(current.sessionId)}/guest-decision`,
        {
          method: "POST",
          headers: {
            "Content-Type": "application/json",
            "x-colink-host-token": this.hostToken,
          },
          body: JSON.stringify({
            guestClientId: pending.clientId,
            decision,
            reason,
          }),
        },
      );

      const body = (await res.json()) as {
        session?: PublicSessionView;
        error?: { message?: string };
      };

      if (!res.ok || !body.session) {
        throw new Error(body.error?.message ?? `Erro HTTP ${res.status}`);
      }

      this.session.set(body.session);
      this.logs.add(
        "NETWORK",
        decision === "approve" ? "SUCCESS" : "WARN",
        decision === "approve"
          ? `Convidado "${pending.name}" aprovado na sessao!`
          : `Pedido de "${pending.name}" recusado.`,
      );

      if (decision === "approve" && this.autoStartStreaming()) {
        const sid = body.session.sessionId;
        setTimeout(() => {
          if (this.session()?.sessionId === sid && this.session()?.approvedGuest) {
            void this.streaming.startStreaming(sid);
          }
        }, 300);
      }
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      this.lastError.set(msg);
      this.logs.add("NETWORK", "ERROR", `Erro ao decidir convidado: ${msg}`);
    } finally {
      this.busy.set(false);
    }
  }

  async closeSession(): Promise<void> {
    const current = this.session();
    const token = this.hostToken;

    this.busy.set(true);
    try {
      if (current && token) {
        const apiUrl = this.apiBaseUrl().replace(/\/+$/, "");
        await fetch(
          `${apiUrl}/api/sessions/${encodeURIComponent(current.sessionId)}`,
          {
            method: "DELETE",
            headers: {
              "Content-Type": "application/json",
              "x-colink-host-token": token,
            },
            body: JSON.stringify({ hostToken: token }),
          },
        ).catch(() => {});
      }
      await this.streaming.stopStreaming();
      await this.gamepad.releaseAll(false);
      this.logs.add("NETWORK", "INFO", "Sessao encerrada e inputs liberados.");
    } finally {
      this.streaming.unbindSignaling();
      this.cleanupSocket();
      this.session.set(null);
      this.hostToken = null;
      this.busy.set(false);
    }
  }

  private async registerHostOnSocket(
    sessionId: string,
    hostToken: string,
  ): Promise<void> {
    const res = await this.signaling.request<{
      ok: boolean;
      session: PublicSessionView;
    }>("host:register", { sessionId, hostToken });
    if (res?.session) {
      this.session.set(res.session);
    }
  }

  private bindSocketListeners(): void {
    this.clearListeners();

    this.unsubs.push(
      this.signaling.on<{
        session: PublicSessionView;
        guest: { clientId: string; name: string };
      }>("session:guest-requested", (payload) => {
        this.session.set(payload.session);
        this.logs.add(
          "NETWORK",
          "WARN",
          `Convidado "${payload.guest.name}" pediu para entrar na sessao!`,
          payload.guest,
        );
      }),
    );

    this.unsubs.push(
      this.signaling.on<{ session: PublicSessionView }>(
        "session:updated",
        (payload) => {
          this.session.set(payload.session);
        },
      ),
    );

    this.unsubs.push(
      this.signaling.on<{ role: string; session: PublicSessionView }>(
        "session:peer-disconnected",
        (payload) => {
          this.session.set(payload.session);
          if (payload.role === "approved_guest") {
            this.logs.add(
              "NETWORK",
              "WARN",
              "O convidado desconectou da sala. Encerrando streaming e liberando inputs.",
            );
            void this.streaming.stopStreaming();
            void this.gamepad.releaseAll(false);
          } else {
            this.logs.add(
              "NETWORK",
              "INFO",
              "Um pedido de entrada pendente foi cancelado pelo convidado.",
            );
          }
        },
      ),
    );

    this.unsubs.push(
      this.signaling.on<{ reason?: string }>("session:closed", (payload) => {
        this.logs.add("NETWORK", "INFO", payload.reason ?? "Sessao encerrada.");
        this.cleanupSocket();
        this.session.set(null);
        this.hostToken = null;
      }),
    );

    this.unsubs.push(
      this.signaling.on<{ quota: TurnQuotaStatus }>(
        "turn:quota-updated",
        (payload) => {
          if (payload?.quota) {
            this.streaming.turnQuota.set(payload.quota);
          }
        },
      ),
    );

    this.unsubs.push(
      this.signaling.on<{ quota: TurnQuotaStatus; reason?: string }>(
        "turn:quota-exceeded",
        (payload) => {
          if (payload?.quota) {
            this.streaming.turnQuota.set(payload.quota);
          }
          const msg =
            payload?.reason ??
            "Limite mensal de seguranca do TURN atingido — streaming encerrado automaticamente.";
          this.lastError.set(msg);
          this.logs.add("NETWORK", "ERROR", msg);
          void this.streaming.stopStreaming();
          void this.gamepad.releaseAll(false);
        },
      ),
    );
  }

  private clearListeners(): void {
    for (const unsub of this.unsubs) {
      unsub();
    }
    this.unsubs = [];
  }

  private cleanupSocket(): void {
    this.clearListeners();
    this.signaling.disconnect();
  }

  ngOnDestroy(): void {
    this.cleanupSocket();
  }
}
