import { JsonPipe } from "@angular/common";
import { Component, inject, signal } from "@angular/core";
import {
  type FocusDelaySeconds,
  type InteractionMode,
} from "../../core/models/gamepad.models";
import { GamepadBridgeService } from "../../core/services/gamepad-bridge.service";
import { VirtualPadComponent } from "./virtual-pad.component";

@Component({
  selector: "app-gamepad-lab",
  imports: [JsonPipe, VirtualPadComponent],
  template: `
    <div class="space-y-5">
      <!-- Page Header + Fine Controls Bar -->
      <div
        class="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-800 bg-slate-900/70 p-4"
      >
        <div>
          <h1 class="text-lg font-bold text-white">
            Laboratorio de Controle Virtual
          </h1>
          <p class="text-xs text-slate-400">
            Controle fino para conectar o gamepad XInput, testar botoes/eixos
            individualmente e executar macros com seguranca.
          </p>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          @if (!gamepad.isConnected()) {
            <button
              type="button"
              [disabled]="gamepad.busy()"
              (click)="gamepad.connect()"
              class="rounded-lg bg-emerald-600 px-3.5 py-2 text-xs font-semibold text-white shadow hover:bg-emerald-500 disabled:opacity-50 cursor-pointer"
            >
              {{ gamepad.busy() ? "Conectando..." : "Conectar Controle Virtual" }}
            </button>
          } @else {
            <button
              type="button"
              (click)="gamepad.releaseAll()"
              class="rounded-lg border border-amber-500/40 bg-amber-500/15 px-3 py-2 text-xs font-semibold text-amber-200 hover:bg-amber-500/25 cursor-pointer"
            >
              Liberar Tudo
            </button>
            <button
              type="button"
              [disabled]="gamepad.busy()"
              (click)="gamepad.disconnect()"
              class="rounded-lg border border-rose-500/40 bg-rose-500/15 px-3 py-2 text-xs font-semibold text-rose-200 hover:bg-rose-500/25 disabled:opacity-50 cursor-pointer"
            >
              Desconectar
            </button>
          }
        </div>
      </div>

      <!-- Mode & Focus Delay Controls -->
      <div class="grid grid-cols-1 gap-3 lg:grid-cols-2">
        <div
          class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-800 bg-slate-900/60 px-4 py-3"
        >
          <div>
            <div class="text-xs font-semibold text-slate-200">
              Modo dos Botoes
            </div>
            <div class="text-[11px] text-slate-400">
              @switch (gamepad.interactionMode()) {
                @case ("hold") {
                  Segurar envia heartbeat a cada 120ms enquanto pressionado.
                }
                @case ("pulse") {
                  Toque envia pulso temporizado (respeita Delay de Foco).
                }
                @case ("lock") {
                  Trava alterna ligado/desligado para testar combos.
                }
              }
            </div>
          </div>

          <div class="flex items-center gap-1 rounded-lg bg-slate-950 p-1 border border-slate-800">
            @for (m of modes; track m.value) {
              <button
                type="button"
                (click)="gamepad.interactionMode.set(m.value)"
                class="rounded-md px-2.5 py-1 text-xs font-semibold transition cursor-pointer"
                [class]="
                  gamepad.interactionMode() === m.value
                    ? 'bg-indigo-600 text-white'
                    : 'text-slate-400 hover:text-slate-200'
                "
              >
                {{ m.label }}
              </button>
            }
          </div>

          @if (gamepad.interactionMode() === "pulse") {
            <div class="flex items-center gap-1.5 text-xs text-slate-300">
              <span class="text-slate-400">Pulso:</span>
              @for (ms of pulseOptions; track ms) {
                <button
                  type="button"
                  (click)="gamepad.pulseDurationMs.set(ms)"
                  class="rounded border px-2 py-0.5 text-[11px] cursor-pointer"
                  [class]="
                    gamepad.pulseDurationMs() === ms
                      ? 'border-indigo-400 bg-indigo-500/20 text-indigo-200'
                      : 'border-slate-700 bg-slate-900 text-slate-400'
                  "
                >
                  {{ ms }}ms
                </button>
              }
            </div>
          }
        </div>

        <div
          class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-800 bg-slate-900/60 px-4 py-3"
        >
          <div>
            <div class="text-xs font-semibold text-slate-200">
              Delay de Foco (para Alt+Tab no jogo)
            </div>
            <div class="text-[11px] text-slate-400">
              Inicia uma contagem regressiva antes de pulsos e macros.
            </div>
          </div>

          <div class="flex items-center gap-1 rounded-lg bg-slate-950 p-1 border border-slate-800">
            @for (sec of delayOptions; track sec) {
              <button
                type="button"
                (click)="gamepad.focusDelaySec.set(sec)"
                class="rounded-md px-2.5 py-1 text-xs font-semibold transition cursor-pointer"
                [class]="
                  gamepad.focusDelaySec() === sec
                    ? 'bg-amber-500 text-slate-950'
                    : 'text-slate-400 hover:text-slate-200'
                "
              >
                {{ sec === 0 ? "0s (Agora)" : sec + "s" }}
              </button>
            }
          </div>
        </div>
      </div>

      <!-- Active Macro / Countdown Banner -->
      @if (gamepad.activeMacro(); as macro) {
        <div
          class="flex flex-wrap items-center justify-between gap-3 rounded-xl border p-3.5"
          [class]="
            macro.phase === 'countdown'
              ? 'border-amber-500/50 bg-amber-500/10'
              : 'border-indigo-500/50 bg-indigo-500/10'
          "
        >
          <div class="min-w-0 flex-1 space-y-1.5">
            <div class="flex items-center gap-2">
              <span
                class="inline-block h-2 w-2 animate-pulse rounded-full"
                [class]="
                  macro.phase === 'countdown' ? 'bg-amber-400' : 'bg-indigo-400'
                "
              ></span>
              <span class="text-xs font-bold text-white">{{ macro.label }}</span>
              <span class="text-xs text-slate-300">— {{ macro.stepLabel }}</span>
            </div>
            <div class="h-1.5 w-full overflow-hidden rounded-full bg-slate-800">
              <div
                class="h-full transition-all duration-150"
                [class]="
                  macro.phase === 'countdown' ? 'bg-amber-400' : 'bg-indigo-500'
                "
                [style.width.%]="macro.progress"
              ></div>
            </div>
          </div>

          <button
            type="button"
            (click)="gamepad.cancelMacro()"
            class="rounded-lg bg-rose-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-rose-500 cursor-pointer"
          >
            Cancelar & Liberar
          </button>
        </div>
      }

      <!-- Main Lab Area -->
      <div class="grid grid-cols-1 gap-5 xl:grid-cols-12">
        <div class="xl:col-span-8">
          <app-virtual-pad />
        </div>

        <!-- Right Side: Macros & JSON Inspector -->
        <div class="space-y-4 xl:col-span-4">
          <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-4 space-y-3">
            <div>
              <h2 class="text-sm font-bold text-white">
                Acoes Rapidas & Macros
              </h2>
              <p class="text-[11px] text-slate-400">
                Todas as macros liberam os controles automaticamente ao terminar
                ou cancelar.
              </p>
            </div>

            <div class="space-y-2">
              <button
                type="button"
                [disabled]="!gamepad.isConnected() || !!gamepad.activeMacro()"
                (click)="gamepad.runJoinPlayer2Macro()"
                class="w-full rounded-xl border border-indigo-500/30 bg-indigo-500/10 p-3 text-left transition hover:bg-indigo-500/20 disabled:opacity-40 cursor-pointer"
              >
                <div class="text-xs font-semibold text-indigo-200">
                  Entrar como Jogador 2 (Start + A)
                </div>
                <div class="text-[11px] text-slate-400">
                  Pulsa Start+A e testa movimento esquerda/direita. Ideal com
                  Delay de Foco 3s no Cult of the Lamb.
                </div>
              </button>

              <button
                type="button"
                [disabled]="!gamepad.isConnected() || !!gamepad.activeMacro()"
                (click)="gamepad.runStickCircleMacro()"
                class="w-full rounded-xl border border-slate-700 bg-slate-950/70 p-3 text-left transition hover:border-slate-600 hover:bg-slate-800/70 disabled:opacity-40 cursor-pointer"
              >
                <div class="text-xs font-semibold text-slate-200">
                  Rotacao 360° (Analogicos + Gatilhos)
                </div>
                <div class="text-[11px] text-slate-400">
                  Varre suavemente os dois analogicos e LT/RT para validar
                  precisao no joy.cpl ou no jogo.
                </div>
              </button>

              <button
                type="button"
                [disabled]="!gamepad.isConnected() || !!gamepad.activeMacro()"
                (click)="gamepad.runFullJoyCplSequence()"
                class="w-full rounded-xl border border-slate-700 bg-slate-950/70 p-3 text-left transition hover:border-slate-600 hover:bg-slate-800/70 disabled:opacity-40 cursor-pointer"
              >
                <div class="text-xs font-semibold text-slate-200">
                  Sequencia Completa (joy.cpl)
                </div>
                <div class="text-[11px] text-slate-400">
                  Testa A, B, X, Y, LB, RB, D-Pad, Select e Start em ordem.
                </div>
              </button>

              <button
                type="button"
                [disabled]="!gamepad.isConnected() || !!gamepad.activeMacro()"
                (click)="gamepad.runWatchdogTest()"
                class="w-full rounded-xl border border-amber-500/35 bg-amber-500/10 p-3 text-left transition hover:bg-amber-500/20 disabled:opacity-40 cursor-pointer"
              >
                <div class="flex items-center justify-between">
                  <span class="text-xs font-semibold text-amber-200">
                    Testar Watchdog (Simular Queda)
                  </span>
                  <span class="rounded bg-amber-500/20 px-1.5 py-0.5 font-mono text-[10px] text-amber-300">
                    {{ gamepad.status().watchdogTimeoutMs }}ms
                  </span>
                </div>
                <div class="mt-0.5 text-[11px] text-slate-400">
                  Envia botao A sem heartbeat e confirma liberacao automatica no
                  backend Rust + Log [WATCHDOG].
                </div>
              </button>
            </div>
          </div>

          <!-- Collapsible JSON Payload Inspector -->
          <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-4">
            <button
              type="button"
              (click)="showPayload.set(!showPayload())"
              class="flex w-full items-center justify-between text-xs font-semibold text-slate-200 cursor-pointer"
            >
              <span>Inspetor de Payload (GamepadState)</span>
              <span class="text-slate-400">
                {{ showPayload() ? "Ocultar" : "Mostrar" }}
              </span>
            </button>

            @if (showPayload()) {
              <pre
                class="mt-3 max-h-56 overflow-auto rounded-xl border border-slate-800 bg-slate-950 p-3 font-mono text-[11px] text-emerald-300"
              >{{ gamepad.currentState() | json }}</pre>
            }
          </div>
        </div>
      </div>
    </div>
  `,
})
export class GamepadLabComponent {
  readonly gamepad = inject(GamepadBridgeService);
  readonly showPayload = signal(false);

  readonly modes: { value: InteractionMode; label: string }[] = [
    { value: "hold", label: "Segurar" },
    { value: "pulse", label: "Toque" },
    { value: "lock", label: "Travar" },
  ];

  readonly pulseOptions = [120, 200, 400];
  readonly delayOptions: FocusDelaySeconds[] = [0, 3, 5];
}
