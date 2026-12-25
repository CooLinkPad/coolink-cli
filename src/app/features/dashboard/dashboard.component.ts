import { Component, inject } from "@angular/core";
import { RouterLink } from "@angular/router";
import { GamepadBridgeService } from "../../core/services/gamepad-bridge.service";

@Component({
  selector: "app-dashboard",
  imports: [RouterLink],
  template: `
    <div class="space-y-5">
      <div>
        <h1 class="text-xl font-bold text-white">Painel do Host CoLink</h1>
        <p class="text-xs text-slate-400">
          Diagnostico do ambiente Windows, prontidao do controle virtual e
          acesso rapido aos testes.
        </p>
      </div>

      <!-- Status Cards -->
      <div class="grid grid-cols-1 gap-4 md:grid-cols-3">
        <!-- Driver Card -->
        <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-4 space-y-3">
          <div class="flex items-center justify-between">
            <span class="text-xs font-semibold uppercase tracking-wider text-slate-400">
              Driver Virtual
            </span>
            <span
              class="rounded-full px-2 py-0.5 text-[11px] font-bold"
              [class]="
                gamepad.driverDiagnostic()?.available
                  ? 'bg-emerald-500/20 text-emerald-300'
                  : 'bg-rose-500/20 text-rose-300'
              "
            >
              {{
                gamepad.driverDiagnostic()
                  ? gamepad.driverDiagnostic()?.available
                    ? "OK"
                    : "AUSENTE"
                  : "VERIFICANDO"
              }}
            </span>
          </div>
          <div class="text-base font-bold text-white">ViGEmBus (X360)</div>
          <p class="text-xs text-slate-400">
            {{
              gamepad.driverDiagnostic()?.message ??
                "Verificando disponibilidade do barramento ViGEmBus..."
            }}
          </p>
          <button
            type="button"
            (click)="gamepad.checkDriver()"
            class="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-slate-800 cursor-pointer"
          >
            Revalidar Driver
          </button>
        </div>

        <!-- Gamepad Slot Card -->
        <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-4 space-y-3">
          <div class="flex items-center justify-between">
            <span class="text-xs font-semibold uppercase tracking-wider text-slate-400">
              Controle Virtual
            </span>
            <span
              class="rounded-full px-2 py-0.5 text-[11px] font-bold"
              [class]="
                gamepad.isConnected()
                  ? 'bg-emerald-500/20 text-emerald-300'
                  : 'bg-slate-800 text-slate-400'
              "
            >
              {{ gamepad.isConnected() ? "CONECTADO" : "OFFLINE" }}
            </span>
          </div>
          <div class="text-base font-bold text-white">
            {{ gamepad.slotLabel() }}
          </div>
          <p class="text-xs text-slate-400">
            Ultimo sequence aplicado:
            <span class="font-mono text-slate-200">
              #{{ gamepad.status().lastSequence ?? 0 }}
            </span>
          </p>
          <div class="flex gap-2">
            @if (!gamepad.isConnected()) {
              <button
                type="button"
                [disabled]="gamepad.busy()"
                (click)="gamepad.connect()"
                class="rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50 cursor-pointer"
              >
                Conectar
              </button>
            } @else {
              <button
                type="button"
                (click)="gamepad.disconnect()"
                class="rounded-lg border border-rose-500/40 bg-rose-500/15 px-3 py-1.5 text-xs font-semibold text-rose-200 hover:bg-rose-500/25 cursor-pointer"
              >
                Desconectar
              </button>
            }
            <a
              routerLink="/lab"
              class="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-slate-800"
            >
              Abrir Lab
            </a>
          </div>
        </div>

        <!-- Watchdog Card -->
        <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-4 space-y-3">
          <div class="flex items-center justify-between">
            <span class="text-xs font-semibold uppercase tracking-wider text-slate-400">
              Watchdog
            </span>
            <span
              class="rounded-full px-2 py-0.5 text-[11px] font-bold"
              [class]="
                gamepad.watchdogValidated()
                  ? 'bg-emerald-500/20 text-emerald-300'
                  : 'bg-amber-500/20 text-amber-300'
              "
            >
              {{ gamepad.watchdogValidated() ? "VALIDADO" : "ATIVO" }}
            </span>
          </div>
          <div class="text-base font-bold text-white">
            Timeout {{ gamepad.status().watchdogTimeoutMs }}ms
          </div>
          <p class="text-xs text-slate-400">
            Liberacoes automaticas nesta sessao:
            <span class="font-mono text-slate-200">
              {{ gamepad.status().watchdogReleases }}
            </span>
          </p>
          <button
            type="button"
            [disabled]="!gamepad.isConnected() || !!gamepad.activeMacro()"
            (click)="gamepad.runWatchdogTest()"
            class="rounded-lg border border-amber-500/40 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-200 hover:bg-amber-500/25 disabled:opacity-40 cursor-pointer"
          >
            Testar Watchdog
          </button>
        </div>
      </div>

      <!-- Contextual XInput Slot Hint -->
      @if (gamepad.isConnected() && gamepad.status().playerSlot === 0) {
        <div
          class="rounded-xl border border-sky-500/30 bg-sky-500/10 p-4 text-xs text-sky-100"
        >
          <div class="font-bold text-sky-200">
            Dica de Slot XInput (Slot 0 = Jogador 1 detectado)
          </div>
          <p class="mt-1 text-sky-100/80">
            O controle virtual pegou o <strong>Slot 0 (Jogador 1)</strong> porque
            nenhum controle fisico XInput estava conectado antes. Isso funciona
            perfeitamente para jogar <strong>Teclado + Controle</strong>. Para
            jogar com <strong>2 controles simultaneos</strong>, ligue seu
            controle fisico primeiro, clique em <em>Desconectar</em> e conecte o
            virtual novamente para ele assumir o <strong>Slot 1 (Jogador 2)</strong>.
          </p>
        </div>
      }

      <!-- Readiness Checklist + Next Phase Card -->
      <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-5 space-y-3">
          <h2 class="text-sm font-bold text-white">
            Checklist de Prontidao — Fase 0.1
          </h2>

          <div class="space-y-2 text-xs">
            <div class="flex items-center justify-between rounded-lg bg-slate-950/70 px-3 py-2.5 border border-slate-800/80">
              <span class="text-slate-200">1. Driver ViGEmBus detectado no Windows</span>
              <span
                [class]="
                  gamepad.driverDiagnostic()?.available
                    ? 'text-emerald-400 font-bold'
                    : 'text-slate-500'
                "
              >
                {{ gamepad.driverDiagnostic()?.available ? "OK" : "Pendente" }}
              </span>
            </div>

            <div class="flex items-center justify-between rounded-lg bg-slate-950/70 px-3 py-2.5 border border-slate-800/80">
              <span class="text-slate-200">2. Controle Xbox 360 virtual conectado</span>
              <span
                [class]="
                  gamepad.isConnected()
                    ? 'text-emerald-400 font-bold'
                    : 'text-slate-500'
                "
              >
                {{ gamepad.isConnected() ? gamepad.slotLabel() : "Pendente" }}
              </span>
            </div>

            <div class="flex items-center justify-between rounded-lg bg-slate-950/70 px-3 py-2.5 border border-slate-800/80">
              <span class="text-slate-200">3. Watchdog testado (liberacao automatica)</span>
              <span
                [class]="
                  gamepad.watchdogValidated()
                    ? 'text-emerald-400 font-bold'
                    : 'text-slate-500'
                "
              >
                {{ gamepad.watchdogValidated() ? "Validado" : "Opcional / Testar" }}
              </span>
            </div>
          </div>
        </div>

        <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-5 space-y-3">
          <div class="flex items-center justify-between">
            <h2 class="text-sm font-bold text-white">
              Sessao Remota & Tailscale
            </h2>
            <span class="rounded-full bg-emerald-500/20 px-2 py-0.5 text-[10px] font-bold text-emerald-300">
              FASE 0.2 ATIVA
            </span>
          </div>
          <p class="text-xs text-slate-400 leading-relaxed">
            Crie uma sala na <code class="text-slate-200">coolink-api</code>,
            copie o link HTTPS via Tailscale Serve e aprove a entrada do
            convidado pelo celular (<code class="text-slate-200">coolink-web</code>).
          </p>
          <div class="flex gap-2">
            <a
              routerLink="/session"
              class="inline-block rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500"
            >
              Abrir Sessao & Rede →
            </a>
            <a
              routerLink="/tutorials"
              class="inline-block rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-slate-800"
            >
              Ver Guias
            </a>
          </div>
        </div>
      </div>
    </div>
  `,
})
export class DashboardComponent {
  readonly gamepad = inject(GamepadBridgeService);
}
