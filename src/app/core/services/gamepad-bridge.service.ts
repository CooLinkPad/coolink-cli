import {
  Injectable,
  InjectionToken,
  OnDestroy,
  computed,
  inject,
  signal,
} from "@angular/core";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  INITIAL_GAMEPAD_STATUS,
  clampAxis,
  clampTrigger,
  cloneGamepadState,
  createNeutralGamepadState,
  isNeutralGamepadState,
  type ActiveMacroState,
  type ApplyOutcome,
  type DriverDiagnostic,
  type FocusDelaySeconds,
  type GamepadButtonKey,
  type GamepadState,
  type GamepadStatus,
  type InteractionMode,
} from "../models/gamepad.models";
import { LogStoreService } from "./log-store.service";

const HEARTBEAT_INTERVAL_MS = 120;
const TAURI_STATUS_EVENT = "colink://gamepad-status";

export interface GamepadIpcAdapter {
  isTauri(): boolean;
  checkDriver(): Promise<DriverDiagnostic>;
  getStatus(): Promise<GamepadStatus>;
  connect(): Promise<GamepadStatus>;
  disconnect(): Promise<GamepadStatus>;
  update(state: GamepadState): Promise<ApplyOutcome>;
  releaseAll(): Promise<GamepadStatus>;
  onStatusChange(
    handler: (status: GamepadStatus) => void,
  ): Promise<UnlistenFn>;
}

function defaultIpcAdapter(): GamepadIpcAdapter {
  const isTauri = () =>
    typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

  return {
    isTauri,
    checkDriver: () => invoke<DriverDiagnostic>("gamepad_check_driver"),
    getStatus: () => invoke<GamepadStatus>("gamepad_status"),
    connect: () => invoke<GamepadStatus>("gamepad_connect"),
    disconnect: () => invoke<GamepadStatus>("gamepad_disconnect"),
    update: (state) => invoke<ApplyOutcome>("gamepad_update", { state }),
    releaseAll: () => invoke<GamepadStatus>("gamepad_release_all"),
    onStatusChange: (handler) =>
      listen<GamepadStatus>(TAURI_STATUS_EVENT, (event) =>
        handler(event.payload),
      ),
  };
}

export const GAMEPAD_IPC_ADAPTER = new InjectionToken<GamepadIpcAdapter>(
  "GAMEPAD_IPC_ADAPTER",
  {
    providedIn: "root",
    factory: defaultIpcAdapter,
  },
);

@Injectable({ providedIn: "root" })
export class GamepadBridgeService implements OnDestroy {
  private readonly ipc = inject(GAMEPAD_IPC_ADAPTER);
  private readonly logs = inject(LogStoreService);

  private sequence = 0;
  private heartbeatTimer: ReturnType<typeof setInterval> | null = null;
  private statusUnlisten: UnlistenFn | null = null;
  private macroAbort: AbortController | null = null;
  private initialized = false;
  private suspendHeartbeat = false;

  readonly isTauriRuntime = this.ipc.isTauri();
  readonly driverDiagnostic = signal<DriverDiagnostic | null>(null);
  readonly status = signal<GamepadStatus>({ ...INITIAL_GAMEPAD_STATUS });
  readonly currentState = signal<GamepadState>(createNeutralGamepadState(0));
  readonly busy = signal<boolean>(false);
  readonly lastError = signal<string | null>(null);
  readonly activeMacro = signal<ActiveMacroState | null>(null);

  readonly interactionMode = signal<InteractionMode>("hold");
  readonly pulseDurationMs = signal<number>(200);
  readonly focusDelaySec = signal<FocusDelaySeconds>(0);

  readonly isConnected = computed(() => this.status().connected);
  readonly watchdogValidated = computed(
    () => this.status().watchdogReleases > 0,
  );
  readonly slotLabel = computed(() => {
    const status = this.status();
    if (!status.connected) {
      return "Desconectado";
    }
    if (status.playerSlot === null) {
      return "Slot pendente";
    }
    return `Slot ${status.playerSlot} (Jogador ${status.playerSlot + 1})`;
  });

  async initialize(): Promise<void> {
    if (this.initialized) {
      return;
    }
    this.initialized = true;

    await this.logs.initTauriListener();

    if (!this.isTauriRuntime) {
      this.logs.add(
        "UI",
        "WARN",
        "Executando fora do Tauri (modo navegador). Comandos do driver Windows estao desabilitados.",
      );
      return;
    }

    try {
      this.statusUnlisten = await this.ipc.onStatusChange((nextStatus) => {
        this.status.set(nextStatus);
        if (!nextStatus.activeInput) {
          this.stopHeartbeat();
          if (!this.suspendHeartbeat) {
            this.currentState.set(createNeutralGamepadState(this.sequence));
          }
        }
      });
    } catch (error) {
      this.logs.add("UI", "WARN", "Falha ao escutar status do gamepad.", {
        error: String(error),
      });
    }

    await this.checkDriver();
    await this.refreshStatus();
  }

  async checkDriver(): Promise<DriverDiagnostic | null> {
    if (!this.isTauriRuntime) {
      return null;
    }
    try {
      const diag = await this.ipc.checkDriver();
      this.driverDiagnostic.set(diag);
      return diag;
    } catch (error) {
      const msg = String(error);
      this.lastError.set(msg);
      this.logs.add("UI", "ERROR", `Falha ao diagnosticar driver: ${msg}`);
      return null;
    }
  }

  async refreshStatus(): Promise<GamepadStatus> {
    if (!this.isTauriRuntime) {
      return this.status();
    }
    try {
      const next = await this.ipc.getStatus();
      this.status.set(next);
      return next;
    } catch (error) {
      this.logs.add("UI", "ERROR", `Erro ao consultar status: ${String(error)}`);
      return this.status();
    }
  }

  async connect(): Promise<boolean> {
    if (!this.isTauriRuntime) {
      this.logs.add("UI", "WARN", "Abra via 'npm run tauri dev' para conectar o controle virtual.");
      return false;
    }
    this.busy.set(true);
    this.lastError.set(null);
    try {
      const next = await this.ipc.connect();
      this.sequence = 0;
      this.status.set(next);
      this.currentState.set(createNeutralGamepadState(0));
      this.logs.add(
        "UI",
        "SUCCESS",
        `Controle virtual pronto (${this.slotLabel()}).`,
      );
      return true;
    } catch (error) {
      const msg = String(error);
      this.lastError.set(msg);
      this.logs.add("UI", "ERROR", `Erro ao conectar controle: ${msg}`);
      return false;
    } finally {
      this.busy.set(false);
    }
  }

  async disconnect(): Promise<void> {
    this.cancelMacroInternal();
    this.stopHeartbeat();
    this.currentState.set(createNeutralGamepadState(0));
    this.sequence = 0;

    if (!this.isTauriRuntime) {
      this.status.update((s) => ({ ...s, connected: false, playerSlot: null, activeInput: false }));
      return;
    }

    this.busy.set(true);
    try {
      const next = await this.ipc.disconnect();
      this.status.set(next);
    } catch (error) {
      const msg = String(error);
      this.lastError.set(msg);
      this.logs.add("UI", "ERROR", `Erro ao desconectar: ${msg}`);
    } finally {
      this.busy.set(false);
    }
  }

  async releaseAll(logFromUi = true): Promise<void> {
    this.cancelMacroInternal();
    this.stopHeartbeat();
    this.suspendHeartbeat = false;
    this.currentState.set(createNeutralGamepadState(this.sequence));

    if (!this.isTauriRuntime || !this.isConnected()) {
      return;
    }

    try {
      const next = await this.ipc.releaseAll();
      this.status.set(next);
      if (logFromUi) {
        this.logs.add("UI", "INFO", "Todos os botoes e eixos zerados.");
      }
    } catch (error) {
      this.logs.add("UI", "ERROR", `Erro em Release All: ${String(error)}`);
    }
  }

  async setButton(button: GamepadButtonKey, pressed: boolean): Promise<void> {
    if (!this.ensureConnectedForAction()) {
      return;
    }
    const next = cloneGamepadState(this.currentState());
    if (next.buttons[button] === pressed) {
      return;
    }
    next.buttons[button] = pressed;
    this.logs.add(
      "UI",
      "DEBUG",
      `Botao ${button} ${pressed ? "pressionado" : "solto"}.`,
    );
    await this.pushState(next);
  }

  async toggleButton(button: GamepadButtonKey): Promise<void> {
    const current = this.currentState().buttons[button];
    await this.setButton(button, !current);
  }

  async pulseButton(
    button: GamepadButtonKey,
    durationMs = this.pulseDurationMs(),
  ): Promise<void> {
    if (!this.ensureConnectedForAction()) {
      return;
    }

    await this.runCancellableTask(
      `pulse-${button}`,
      `Pulso ${button} (${durationMs}ms)`,
      async (signal, setStep) => {
        setStep(`Pressionando ${button}...`, 40);
        const pressed = cloneGamepadState(this.currentState());
        pressed.buttons[button] = true;
        await this.pushState(pressed);
        this.logs.add("UI", "INFO", `Pulso no botao ${button} por ${durationMs}ms.`);

        await this.delay(durationMs, signal);

        setStep(`Soltando ${button}...`, 90);
        const released = cloneGamepadState(this.currentState());
        released.buttons[button] = false;
        await this.pushState(released);
      },
    );
  }

  async setStick(
    stick: "left" | "right",
    x: number,
    y: number,
  ): Promise<void> {
    if (!this.ensureConnectedForAction()) {
      return;
    }
    const next = cloneGamepadState(this.currentState());
    const cx = clampAxis(x);
    const cy = clampAxis(y);

    if (stick === "left") {
      if (next.axes.leftX === cx && next.axes.leftY === cy) {
        return;
      }
      next.axes.leftX = cx;
      next.axes.leftY = cy;
    } else {
      if (next.axes.rightX === cx && next.axes.rightY === cy) {
        return;
      }
      next.axes.rightX = cx;
      next.axes.rightY = cy;
    }

    await this.pushState(next);
  }

  async setTrigger(trigger: "left" | "right", value: number): Promise<void> {
    if (!this.ensureConnectedForAction()) {
      return;
    }
    const next = cloneGamepadState(this.currentState());
    const clamped = clampTrigger(value);

    if (trigger === "left") {
      if (next.triggers.left === clamped) {
        return;
      }
      next.triggers.left = clamped;
    } else {
      if (next.triggers.right === clamped) {
        return;
      }
      next.triggers.right = clamped;
    }

    await this.pushState(next);
  }

  async runJoinPlayer2Macro(): Promise<void> {
    if (!this.ensureConnectedForAction()) {
      return;
    }

    await this.runCancellableTask(
      "join-p2",
      "Entrar como Jogador 2 (Start + A)",
      async (signal, setStep) => {
        setStep("Enviando Start + A...", 25);
        const startA = createNeutralGamepadState();
        startA.buttons.Start = true;
        startA.buttons.A = true;
        await this.pushState(startA);
        this.logs.add("UI", "INFO", "Macro Jogador 2: Start + A pressionados.");
        await this.delay(260, signal);

        setStep("Liberando botoes...", 50);
        await this.pushState(createNeutralGamepadState());
        await this.delay(300, signal);

        setStep("Movendo analogico esquerdo (Direita)...", 70);
        const right = createNeutralGamepadState();
        right.axes.leftX = 0.85;
        await this.pushState(right);
        await this.delay(320, signal);

        setStep("Movendo analogico esquerdo (Esquerda)...", 88);
        const left = createNeutralGamepadState();
        left.axes.leftX = -0.85;
        await this.pushState(left);
        await this.delay(320, signal);

        setStep("Retornando ao neutro...", 100);
        await this.pushState(createNeutralGamepadState());
        this.logs.add("UI", "SUCCESS", "Macro Jogador 2 finalizada.");
      },
    );
  }

  async runStickCircleMacro(): Promise<void> {
    if (!this.ensureConnectedForAction()) {
      return;
    }

    await this.runCancellableTask(
      "stick-circle",
      "Rotacao 360° dos Analogicos + Gatilhos",
      async (signal, setStep) => {
        const frames = 36;
        this.logs.add("UI", "INFO", "Iniciando rotacao 360° dos analogicos.");
        for (let i = 0; i <= frames; i++) {
          const angle = (i / frames) * Math.PI * 2;
          const progress = Math.round((i / frames) * 100);
          setStep(`Frame ${i}/${frames} (angulo ${Math.round((i / frames) * 360)}°)`, progress);

          const state = createNeutralGamepadState();
          state.axes.leftX = clampAxis(Math.cos(angle));
          state.axes.leftY = clampAxis(Math.sin(angle));
          state.axes.rightX = clampAxis(-Math.cos(angle));
          state.axes.rightY = clampAxis(Math.sin(angle));
          state.triggers.left = clampTrigger(i / frames);
          state.triggers.right = clampTrigger(1 - i / frames);
          await this.pushState(state);

          await this.delay(60, signal);
        }
        await this.pushState(createNeutralGamepadState());
        this.logs.add("UI", "SUCCESS", "Rotacao 360° concluida.");
      },
    );
  }

  async runFullJoyCplSequence(): Promise<void> {
    if (!this.ensureConnectedForAction()) {
      return;
    }

    const buttons: GamepadButtonKey[] = [
      "A",
      "B",
      "X",
      "Y",
      "LB",
      "RB",
      "up",
      "right",
      "down",
      "left",
      "Select",
      "Start",
    ];

    await this.runCancellableTask(
      "joy-cpl-full",
      "Sequencia Completa (joy.cpl)",
      async (signal, setStep) => {
        this.logs.add("UI", "INFO", "Iniciando sequencia completa de botoes para joy.cpl.");
        for (let idx = 0; idx < buttons.length; idx++) {
          const btn = buttons[idx];
          const progress = Math.round(((idx + 1) / (buttons.length + 1)) * 100);
          setStep(`Testando botao ${btn}`, progress);

          const pressed = createNeutralGamepadState();
          pressed.buttons[btn] = true;
          await this.pushState(pressed);
          await this.delay(240, signal);

          await this.pushState(createNeutralGamepadState());
          await this.delay(110, signal);
        }

        setStep("Concluindo com neutro...", 100);
        await this.pushState(createNeutralGamepadState());
        this.logs.add("UI", "SUCCESS", "Sequencia joy.cpl concluida com sucesso.");
      },
    );
  }

  async runWatchdogTest(): Promise<void> {
    if (!this.ensureConnectedForAction()) {
      return;
    }

    const timeoutMs = this.status().watchdogTimeoutMs || 400;

    await this.runCancellableTask(
      "watchdog-test",
      `Teste do Watchdog (${timeoutMs}ms sem heartbeat)`,
      async (signal, setStep) => {
        const beforeReleases = this.status().watchdogReleases;

        setStep("Enviando botao A SEM heartbeat (simulando queda de rede)...", 30);
        this.stopHeartbeat();
        this.suspendHeartbeat = true;

        const stuck = createNeutralGamepadState();
        stuck.buttons.A = true;
        await this.pushState(stuck, false);
        this.logs.add(
          "UI",
          "WARN",
          `Botao A enviado sem heartbeat. Aguardando disparo automatico do watchdog (${timeoutMs}ms)...`,
        );

        await this.delay(timeoutMs + 250, signal);

        setStep("Verificando liberacao automatica...", 90);
        const after = await this.refreshStatus();
        this.suspendHeartbeat = false;
        this.currentState.set(createNeutralGamepadState(this.sequence));

        if (after.watchdogReleases > beforeReleases && !after.activeInput) {
          this.logs.add(
            "UI",
            "SUCCESS",
            `Watchdog validado! Total de liberacoes automaticas: ${after.watchdogReleases}.`,
          );
        } else {
          this.logs.add(
            "UI",
            "WARN",
            "Watchdog nao incrementou no tempo esperado; verifique o status.",
            after,
          );
        }
      },
      false,
    );
  }

  cancelMacro(): void {
    if (!this.activeMacro()) {
      return;
    }
    this.logs.add("UI", "WARN", `Acao cancelada: ${this.activeMacro()?.label}.`);
    void this.releaseAll(false);
  }

  private cancelMacroInternal(): void {
    if (this.macroAbort) {
      this.macroAbort.abort();
      this.macroAbort = null;
    }
    this.activeMacro.set(null);
    this.suspendHeartbeat = false;
  }

  private ensureConnectedForAction(): boolean {
    if (!this.isTauriRuntime) {
      this.logs.add("UI", "WARN", "Modo navegador: execute no Tauri para enviar comandos.");
      return false;
    }
    if (!this.isConnected()) {
      this.logs.add("UI", "WARN", "Conecte o controle virtual antes de enviar acoes.");
      return false;
    }
    return true;
  }

  private async runCancellableTask(
    id: string,
    label: string,
    task: (
      signal: AbortSignal,
      setStep: (stepLabel: string, progress: number) => void,
    ) => Promise<void>,
    respectFocusDelay = true,
  ): Promise<void> {
    this.cancelMacroInternal();
    const controller = new AbortController();
    this.macroAbort = controller;

    const delaySec = respectFocusDelay ? this.focusDelaySec() : 0;

    try {
      if (delaySec > 0) {
        this.logs.add(
          "UI",
          "INFO",
          `Contagem regressiva de ${delaySec}s para "${label}" — troque para a janela do jogo agora.`,
        );
        for (let remaining = delaySec; remaining > 0; remaining--) {
          this.activeMacro.set({
            id,
            label,
            phase: "countdown",
            countdownRemaining: remaining,
            stepLabel: `Mude para o jogo... iniciando em ${remaining}s`,
            progress: Math.round(((delaySec - remaining) / delaySec) * 100),
          });
          await this.delay(1000, controller.signal);
        }
      }

      const setStep = (stepLabel: string, progress: number) => {
        this.activeMacro.set({
          id,
          label,
          phase: "running",
          countdownRemaining: 0,
          stepLabel,
          progress,
        });
      };

      setStep("Executando...", 5);
      await task(controller.signal, setStep);
    } catch (error) {
      if (error instanceof DOMException && error.name === "AbortError") {
        return;
      }
      this.logs.add("UI", "ERROR", `Erro durante "${label}": ${String(error)}`);
    } finally {
      if (this.macroAbort === controller) {
        this.macroAbort = null;
        this.activeMacro.set(null);
        this.suspendHeartbeat = false;
      }
    }
  }

  private async pushState(
    nextState: GamepadState,
    allowHeartbeat = true,
  ): Promise<void> {
    this.sequence += 1;
    const payload = cloneGamepadState(nextState, this.sequence);
    this.currentState.set(payload);

    const active = !isNeutralGamepadState(payload);
    if (active && allowHeartbeat && !this.suspendHeartbeat) {
      this.startHeartbeat();
    } else if (!active) {
      this.stopHeartbeat();
    }

    if (!this.isTauriRuntime) {
      return;
    }

    try {
      await this.ipc.update(payload);
      this.status.update((s) => ({
        ...s,
        lastSequence: payload.sequence,
        activeInput: active,
      }));
    } catch (error) {
      this.stopHeartbeat();
      this.logs.add("UI", "ERROR", `Falha ao enviar GamepadState: ${String(error)}`);
    }
  }

  private startHeartbeat(): void {
    if (this.heartbeatTimer !== null) {
      return;
    }
    this.heartbeatTimer = setInterval(() => {
      if (
        !this.isConnected() ||
        this.suspendHeartbeat ||
        isNeutralGamepadState(this.currentState())
      ) {
        this.stopHeartbeat();
        return;
      }
      void this.pushState(this.currentState(), true);
    }, HEARTBEAT_INTERVAL_MS);
  }

  private stopHeartbeat(): void {
    if (this.heartbeatTimer !== null) {
      clearInterval(this.heartbeatTimer);
      this.heartbeatTimer = null;
    }
  }

  private delay(ms: number, signal: AbortSignal): Promise<void> {
    return new Promise((resolve, reject) => {
      if (signal.aborted) {
        reject(new DOMException("Aborted", "AbortError"));
        return;
      }
      const timer = setTimeout(() => {
        signal.removeEventListener("abort", onAbort);
        resolve();
      }, ms);

      const onAbort = () => {
        clearTimeout(timer);
        reject(new DOMException("Aborted", "AbortError"));
      };

      signal.addEventListener("abort", onAbort, { once: true });
    });
  }

  ngOnDestroy(): void {
    this.cancelMacroInternal();
    this.stopHeartbeat();
    this.statusUnlisten?.();
    this.statusUnlisten = null;
  }
}
