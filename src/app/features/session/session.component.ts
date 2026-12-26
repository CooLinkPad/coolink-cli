import { Component, OnInit, inject, signal } from "@angular/core";
import { FormsModule } from "@angular/forms";
import { RouterLink } from "@angular/router";
import { GamepadBridgeService } from "../../core/services/gamepad-bridge.service";
import { SessionHostService } from "../../core/services/session-host.service";
import { StreamingHostService } from "../../core/services/streaming-host.service";

@Component({
  selector: "app-session",
  imports: [FormsModule, RouterLink],
  template: `
    <div class="space-y-5">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 class="text-xl font-bold text-white">Sessao, Rede & Streaming</h1>
          <p class="text-xs text-slate-400">
            Crie a sala local, aprove o convidado e transmita o jogo via WebRTC
            nativo (WGC + H.264 + WASAPI/Opus + DataChannel).
          </p>
        </div>

        <div class="flex items-center gap-2">
          <button
            type="button"
            (click)="sessionHost.refreshNetworkStatus()"
            class="rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-slate-800 cursor-pointer"
          >
            Checar Rede
          </button>
          <button
            type="button"
            (click)="sessionHost.checkApiHealth()"
            class="rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-slate-800 cursor-pointer"
          >
            Testar API
          </button>
        </div>
      </div>

      <!-- Network & API Status Row -->
      <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <!-- Tailscale / LAN Card -->
        <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-4 space-y-3">
          <div class="flex items-center justify-between">
            <span class="text-xs font-semibold uppercase tracking-wider text-slate-400">
              Rede Privada (Tailscale / LAN)
            </span>
            <span
              class="rounded-full px-2 py-0.5 text-[11px] font-bold"
              [class]="
                sessionHost.networkStatus()?.connected
                  ? 'bg-emerald-500/20 text-emerald-300'
                  : sessionHost.networkStatus()?.lanIpv4
                    ? 'bg-sky-500/20 text-sky-300'
                    : 'bg-amber-500/20 text-amber-300'
              "
            >
              {{
                sessionHost.networkStatus()?.connected
                  ? "TAILSCALE OK"
                  : sessionHost.networkStatus()?.lanIpv4
                    ? "LAN ATIVA"
                    : "VERIFICAR"
              }}
            </span>
          </div>

          <p class="text-xs text-slate-300">
            {{
              sessionHost.networkStatus()?.message ??
                "Consultando status da rede..."
            }}
          </p>

          @if (sessionHost.networkStatus()?.dnsName) {
            <div class="rounded-lg border border-slate-800 bg-slate-950/70 p-2.5 font-mono text-[11px] text-emerald-300">
              Tailscale: https://{{ sessionHost.networkStatus()?.dnsName }}
            </div>
          }

          @if (sessionHost.networkStatus()?.lanIpv4; as lanIp) {
            <div class="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950/70 px-3 py-2 text-[11px]">
              <span class="font-mono text-sky-300">LAN: {{ lanIp }}</span>
              <div class="flex items-center gap-1.5">
                <button
                  type="button"
                  (click)="sessionHost.publicBaseUrl.set('http://' + lanIp + ':3840')"
                  class="rounded bg-slate-800 px-2 py-0.5 text-[10px] font-semibold text-slate-200 hover:bg-slate-700 cursor-pointer"
                >
                  Usar :3840
                </button>
                <button
                  type="button"
                  (click)="sessionHost.publicBaseUrl.set('http://' + lanIp + ':4200')"
                  class="rounded bg-slate-800 px-2 py-0.5 text-[10px] font-semibold text-slate-200 hover:bg-slate-700 cursor-pointer"
                >
                  Usar :4200 (dev)
                </button>
              </div>
            </div>
          }
        </div>

        <!-- Local API Card -->
        <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-4 space-y-3">
          <div class="flex items-center justify-between">
            <span class="text-xs font-semibold uppercase tracking-wider text-slate-400">
              Servidor Local (coolink-api)
            </span>
            <span
              class="rounded-full px-2 py-0.5 text-[11px] font-bold"
              [class]="
                sessionHost.apiReachable()
                  ? 'bg-emerald-500/20 text-emerald-300'
                  : 'bg-rose-500/20 text-rose-300'
              "
            >
              {{ sessionHost.apiReachable() ? "ONLINE" : "OFFLINE" }}
            </span>
          </div>

          <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
            <label class="block space-y-1">
              <span class="text-[11px] text-slate-400">API Local (HTTP)</span>
              <input
                type="text"
                [ngModel]="sessionHost.apiBaseUrl()"
                (ngModelChange)="sessionHost.apiBaseUrl.set($event)"
                [disabled]="sessionHost.hasActiveSession()"
                class="w-full rounded-lg border border-slate-800 bg-slate-950 px-2.5 py-1.5 font-mono text-xs text-slate-200 focus:border-indigo-500 focus:outline-none disabled:opacity-50"
              />
            </label>

            <label class="block space-y-1">
              <span class="text-[11px] text-slate-400">URL para o Celular</span>
              <input
                type="text"
                [ngModel]="sessionHost.publicBaseUrl()"
                (ngModelChange)="sessionHost.publicBaseUrl.set($event)"
                class="w-full rounded-lg border border-slate-800 bg-slate-950 px-2.5 py-1.5 font-mono text-xs text-slate-200 focus:border-indigo-500 focus:outline-none"
              />
            </label>
          </div>

          <div class="flex items-center justify-between text-[11px] text-slate-400">
            <span>
              WebSocket:
              <strong class="text-slate-200">{{ sessionHost.socketState() }}</strong>
            </span>
            @if (!sessionHost.apiReachable()) {
              <span class="text-rose-300">
                Execute <code>npm start</code> em <code>coolink-api</code>
              </span>
            }
          </div>

          @if (streaming.turnQuota(); as quota) {
            <div class="rounded-lg border border-slate-800 bg-slate-950/70 p-2.5 space-y-1.5">
              <div class="flex items-center justify-between text-[11px]">
                <span class="font-semibold text-slate-300">
                  Cota Cloudflare TURN ({{ quota.month }})
                </span>
                <span
                  class="font-mono font-bold"
                  [class]="
                    quota.blocked
                      ? 'text-rose-300'
                      : quota.warningThresholdReached
                        ? 'text-amber-300'
                        : 'text-emerald-300'
                  "
                >
                  {{ quota.usedGb.toFixed(2) }} / {{ quota.limitGb }} GB
                  ({{ quota.percentUsed }}%)
                </span>
              </div>
              <div class="h-1.5 w-full overflow-hidden rounded-full bg-slate-800">
                <div
                  class="h-full transition-all"
                  [style.width.%]="quota.percentUsed"
                  [class]="
                    quota.blocked
                      ? 'bg-rose-500'
                      : quota.warningThresholdReached
                        ? 'bg-amber-400'
                        : 'bg-emerald-500'
                  "
                ></div>
              </div>
              <div class="flex items-center justify-between text-[10px] text-slate-400">
                <span>
                  @if (quota.blocked) {
                    Bloqueado ({{ quota.blockReason }}) — somente P2P/STUN
                  } @else if (quota.configured) {
                    STUN + TURN protegido • {{ quota.dailyIssues }}/{{ quota.maxIssuesPerDay }} hoje
                  } @else {
                    Somente STUN gratuito (TURN nao configurado)
                  }
                </span>
                <span>Margem gratis: 1000 GB</span>
              </div>
            </div>
          }
        </div>
      </div>

      @if (sessionHost.lastError() || streaming.lastError()) {
        <div
          class="rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-xs text-rose-200"
        >
          {{ sessionHost.lastError() ?? streaming.lastError() }}
        </div>
      }

      <!-- Session Create OR Active Session Panel -->
      @if (!sessionHost.hasActiveSession()) {
        <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-5 space-y-4">
          <div>
            <h2 class="text-base font-bold text-white">Iniciar Nova Sessao</h2>
            <p class="text-xs text-slate-400">
              Gera um codigo de convite aleatorio e temporario. O convidado so
              entra apos sua aprovacao explicita.
            </p>
          </div>

          <div class="grid grid-cols-1 gap-3 md:grid-cols-3">
            <label class="block space-y-1">
              <span class="text-xs font-medium text-slate-300">Nome do Host</span>
              <input
                type="text"
                [ngModel]="hostName()"
                (ngModelChange)="hostName.set($event)"
                class="w-full rounded-lg border border-slate-800 bg-slate-950 px-3 py-2 text-xs text-white focus:border-indigo-500 focus:outline-none"
              />
            </label>

            <label class="block space-y-1">
              <span class="text-xs font-medium text-slate-300">Jogo</span>
              <input
                type="text"
                [ngModel]="gameTitle()"
                (ngModelChange)="gameTitle.set($event)"
                class="w-full rounded-lg border border-slate-800 bg-slate-950 px-3 py-2 text-xs text-white focus:border-indigo-500 focus:outline-none"
              />
            </label>

            <label class="block space-y-1">
              <span class="text-xs font-medium text-slate-300">Validade do Convite</span>
              <select
                [ngModel]="ttlSeconds()"
                (ngModelChange)="ttlSeconds.set(+$event)"
                class="w-full rounded-lg border border-slate-800 bg-slate-950 px-3 py-2 text-xs text-white focus:border-indigo-500 focus:outline-none"
              >
                <option [value]="300">5 minutos</option>
                <option [value]="600">10 minutos</option>
                <option [value]="1800">30 minutos</option>
              </select>
            </label>
          </div>

          <div class="flex flex-wrap items-center justify-between gap-3 pt-1">
            <div class="text-xs text-slate-400">
              Limite MVP: <strong class="text-slate-200">1 convidado</strong> •
              Aprovacao obrigatoria
            </div>
            <button
              type="button"
              [disabled]="sessionHost.busy()"
              (click)="startSession()"
              class="rounded-xl bg-indigo-600 px-5 py-2.5 text-xs font-bold text-white shadow-lg shadow-indigo-600/20 transition hover:bg-indigo-500 disabled:opacity-50 cursor-pointer"
            >
              {{
                sessionHost.busy()
                  ? "Criando sala..."
                  : "Iniciar Sessao & Gerar Convite"
              }}
            </button>
          </div>
        </div>
      } @else if (sessionHost.session(); as active) {
        <div class="space-y-4">
          <!-- Pending Approval Alert -->
          @if (active.pendingGuest; as pending) {
            <div
              class="flex flex-wrap items-center justify-between gap-4 rounded-2xl border-2 border-amber-500/60 bg-amber-500/10 p-5 shadow-lg"
            >
              <div class="space-y-1">
                <div class="flex items-center gap-2">
                  <span class="h-2.5 w-2.5 animate-ping rounded-full bg-amber-400"></span>
                  <span class="text-xs font-bold uppercase tracking-wider text-amber-300">
                    Solicitacao de Entrada
                  </span>
                </div>
                <div class="text-base font-bold text-white">
                  "{{ pending.name }}" quer entrar na sessao
                </div>
              </div>

              <div class="flex items-center gap-2">
                <button
                  type="button"
                  [disabled]="sessionHost.busy()"
                  (click)="sessionHost.decideGuest('reject', 'Recusado pelo Host')"
                  class="rounded-xl border border-rose-500/50 bg-rose-500/15 px-4 py-2 text-xs font-bold text-rose-200 hover:bg-rose-500/25 cursor-pointer"
                >
                  Recusar
                </button>
                <button
                  type="button"
                  [disabled]="sessionHost.busy()"
                  (click)="sessionHost.decideGuest('approve')"
                  class="rounded-xl bg-emerald-600 px-5 py-2 text-xs font-bold text-white shadow hover:bg-emerald-500 cursor-pointer"
                >
                  Aprovar Entrada
                </button>
              </div>
            </div>
          }

          <!-- Active Room Card -->
          <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-5 space-y-4">
            <div class="flex flex-wrap items-center justify-between gap-3">
              <div>
                <div class="text-xs text-slate-400">Sessao ativa • {{ active.gameTitle }}</div>
                <div class="mt-1 flex items-center gap-3">
                  <span class="font-mono text-2xl font-black tracking-widest text-indigo-300">
                    {{ sessionHost.formattedInviteCode() }}
                  </span>
                  <button
                    type="button"
                    (click)="copyText(active.inviteCode, 'code')"
                    class="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-xs font-medium text-slate-200 hover:bg-slate-800 cursor-pointer"
                  >
                    {{ copiedKey() === "code" ? "Copiado!" : "Copiar Codigo" }}
                  </button>
                </div>
              </div>

              <button
                type="button"
                [disabled]="sessionHost.busy()"
                (click)="sessionHost.closeSession()"
                class="rounded-xl border border-rose-500/40 bg-rose-500/15 px-4 py-2 text-xs font-bold text-rose-200 hover:bg-rose-500/25 cursor-pointer"
              >
                Encerrar Sessao
              </button>
            </div>

            <!-- Shareable Link -->
            <div class="flex items-center gap-2 rounded-xl border border-slate-800 bg-slate-950 p-2.5">
              <code class="min-w-0 flex-1 truncate text-xs text-emerald-300">
                {{ sessionHost.inviteUrl() }}
              </code>
              <button
                type="button"
                (click)="copyText(sessionHost.inviteUrl(), 'url')"
                class="shrink-0 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500 cursor-pointer"
              >
                {{ copiedKey() === "url" ? "Link Copiado!" : "Copiar Link" }}
              </button>
            </div>

            <!-- Guest & Gamepad Status -->
            <div class="grid grid-cols-1 gap-3 md:grid-cols-2">
              <div class="rounded-xl border border-slate-800 bg-slate-950/70 p-3.5">
                <div class="text-[11px] uppercase tracking-wider text-slate-500">
                  Convidado (Jogador 2)
                </div>
                @if (active.approvedGuest; as guest) {
                  <div class="mt-1 flex items-center gap-2">
                    <span class="h-2 w-2 rounded-full bg-emerald-400"></span>
                    <span class="text-sm font-bold text-emerald-300">
                      {{ guest.name }} conectado
                    </span>
                  </div>
                } @else {
                  <div class="mt-1 text-sm font-semibold text-slate-300">
                    Aguardando convidado abrir o link...
                  </div>
                }
              </div>

              <div class="rounded-xl border border-slate-800 bg-slate-950/70 p-3.5 flex items-center justify-between gap-2">
                <div>
                  <div class="text-[11px] uppercase tracking-wider text-slate-500">
                    Controle Virtual Windows
                  </div>
                  <div class="mt-1 text-sm font-bold text-white">
                    {{ gamepad.slotLabel() }}
                  </div>
                </div>
                @if (!gamepad.isConnected()) {
                  <button
                    type="button"
                    (click)="gamepad.connect()"
                    class="rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-emerald-500 cursor-pointer"
                  >
                    Conectar Pad
                  </button>
                } @else {
                  <a
                    routerLink="/lab"
                    class="rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-slate-800"
                  >
                    Abrir Lab
                  </a>
                }
              </div>
            </div>
          </div>

          <!-- Streaming & Capture Controls Card -->
          <div class="rounded-2xl border border-slate-800 bg-slate-900/70 p-5 space-y-4">
            <div class="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h2 class="text-base font-bold text-white">
                  Transmissao do Jogo (WebRTC Nativo)
                </h2>
                <p class="text-xs text-slate-400">
                  Escolha a janela do jogo, ajuste qualidade e inicie o stream
                  de video, audio e controle remoto.
                </p>
              </div>

              <div class="flex items-center gap-2">
                <button
                  type="button"
                  (click)="streaming.refreshTargets()"
                  class="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-slate-800 cursor-pointer"
                >
                  Atualizar Janelas
                </button>

                @if (!streaming.stats().active) {
                  <button
                    type="button"
                    [disabled]="!active.approvedGuest || streaming.busy()"
                    (click)="streaming.startStreaming(active.sessionId)"
                    [title]="
                      !active.approvedGuest
                        ? 'Aprove um convidado conectado no link acima para iniciar o streaming'
                        : 'Iniciar transmissao WebRTC para o convidado'
                    "
                    class="rounded-xl bg-emerald-600 px-4 py-2 text-xs font-bold text-white shadow hover:bg-emerald-500 disabled:opacity-40 cursor-pointer disabled:cursor-not-allowed"
                  >
                    {{
                      streaming.busy()
                        ? "Iniciando..."
                        : !active.approvedGuest
                          ? "Aguardando Convidado Aprovado..."
                          : "Iniciar Streaming & Controle"
                    }}
                  </button>
                } @else {
                  <button
                    type="button"
                    [disabled]="streaming.busy()"
                    (click)="streaming.startStreaming(active.sessionId)"
                    class="rounded-xl border border-indigo-500/40 bg-indigo-500/15 px-3 py-2 text-xs font-semibold text-indigo-200 hover:bg-indigo-500/25 disabled:opacity-50 cursor-pointer"
                  >
                    Reconectar Stream
                  </button>
                  <button
                    type="button"
                    [disabled]="streaming.busy()"
                    (click)="streaming.stopStreaming()"
                    class="rounded-xl bg-rose-600 px-4 py-2 text-xs font-bold text-white shadow hover:bg-rose-500 disabled:opacity-50 cursor-pointer"
                  >
                    Parar Streaming
                  </button>
                }
              </div>
            </div>

            <!-- Target Picker & Quality Controls -->
            <div class="grid grid-cols-1 gap-3 md:grid-cols-12">
              <label class="block space-y-1 md:col-span-5">
                <span class="text-xs font-medium text-slate-300">
                  Janela ou Monitor de Captura
                </span>
                <select
                  [ngModel]="streaming.selectedTargetId()"
                  (ngModelChange)="streaming.selectedTargetId.set($event)"
                  [disabled]="streaming.stats().active"
                  class="w-full rounded-lg border border-slate-800 bg-slate-950 px-3 py-2 text-xs text-white focus:border-indigo-500 focus:outline-none disabled:opacity-50"
                >
                  @for (t of streaming.targets(); track t.id) {
                    <option [value]="t.id">
                      [{{ t.kind === "window" ? "Janela" : "Monitor" }}]
                      {{ t.title }}
                    </option>
                  }
                </select>
              </label>

              <label class="block space-y-1 md:col-span-2">
                <span class="text-xs font-medium text-slate-300">Resolucao</span>
                <select
                  [ngModel]="streaming.config().resolution"
                  (ngModelChange)="streaming.updateConfig({ resolution: $event })"
                  [disabled]="streaming.stats().active"
                  class="w-full rounded-lg border border-slate-800 bg-slate-950 px-3 py-2 text-xs text-white focus:border-indigo-500 focus:outline-none disabled:opacity-50"
                >
                  <option value="480p">480p</option>
                  <option value="720p">720p</option>
                  <option value="1080p">1080p</option>
                </select>
              </label>

              <label class="block space-y-1 md:col-span-2">
                <span class="text-xs font-medium text-slate-300">FPS</span>
                <select
                  [ngModel]="streaming.config().fps"
                  (ngModelChange)="streaming.updateConfig({ fps: +$event === 30 ? 30 : 60 })"
                  [disabled]="streaming.stats().active"
                  class="w-full rounded-lg border border-slate-800 bg-slate-950 px-3 py-2 text-xs text-white focus:border-indigo-500 focus:outline-none disabled:opacity-50"
                >
                  <option [value]="30">30 FPS</option>
                  <option [value]="60">60 FPS</option>
                </select>
              </label>

              <label class="block space-y-1 md:col-span-3">
                <span class="text-xs font-medium text-slate-300">
                  Bitrate: {{ streaming.config().bitrateMbps }} Mbps
                </span>
                <input
                  type="range"
                  min="2"
                  max="12"
                  step="1"
                  [ngModel]="streaming.config().bitrateMbps"
                  (ngModelChange)="streaming.updateConfig({ bitrateMbps: +$event })"
                  [disabled]="streaming.stats().active"
                  class="w-full accent-indigo-500 mt-2 cursor-pointer disabled:opacity-50"
                />
              </label>
            </div>

            <div class="flex flex-wrap items-center gap-5 text-xs text-slate-300">
              <label class="flex items-center gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  [ngModel]="sessionHost.autoStartStreaming()"
                  (ngModelChange)="sessionHost.autoStartStreaming.set($event)"
                  class="accent-emerald-500 rounded"
                />
                Iniciar streaming automaticamente ao aprovar convidado
              </label>

              <label class="flex items-center gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  [ngModel]="streaming.config().audioEnabled"
                  (ngModelChange)="streaming.updateConfig({ audioEnabled: $event })"
                  [disabled]="streaming.stats().active"
                  class="accent-indigo-500 rounded"
                />
                Capturar audio do PC (WASAPI + Opus)
              </label>

              <label class="flex items-center gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  [ngModel]="streaming.config().captureCursor"
                  (ngModelChange)="streaming.updateConfig({ captureCursor: $event })"
                  [disabled]="streaming.stats().active"
                  class="accent-indigo-500 rounded"
                />
                Exibir cursor do mouse
              </label>
            </div>

            @if (streaming.selectedTarget()?.kind === "monitor") {
              <div
                class="rounded-xl border border-amber-500/35 bg-amber-500/10 px-3.5 py-2 text-xs text-amber-200"
              >
                Aviso de privacidade: captura de <strong>tela inteira (Monitor)</strong> selecionada. Sempre que possivel, selecione apenas a janela do jogo.
              </div>
            }

            <!-- Live Streaming Telemetry -->
            @if (streaming.stats().active) {
              <div class="grid grid-cols-2 gap-2.5 sm:grid-cols-5">
                <div class="rounded-xl border border-slate-800 bg-slate-950/80 p-3">
                  <div class="text-[10px] uppercase text-slate-500">ICE / Peer</div>
                  <div class="mt-0.5 font-mono text-xs font-bold text-emerald-300">
                    {{ streaming.stats().iceState }}
                  </div>
                </div>
                <div class="rounded-xl border border-slate-800 bg-slate-950/80 p-3">
                  <div class="text-[10px] uppercase text-slate-500">DataChannel</div>
                  <div
                    class="mt-0.5 font-mono text-xs font-bold"
                    [class]="
                      streaming.stats().dataChannelState === 'open'
                        ? 'text-emerald-300'
                        : 'text-amber-300'
                    "
                  >
                    {{ streaming.stats().dataChannelState }}
                  </div>
                </div>
                <div class="rounded-xl border border-slate-800 bg-slate-950/80 p-3">
                  <div class="text-[10px] uppercase text-slate-500">Video FPS</div>
                  <div class="mt-0.5 font-mono text-xs font-bold text-indigo-300">
                    {{ streaming.stats().actualFps }} / {{ streaming.stats().targetFps }}
                  </div>
                </div>
                <div class="rounded-xl border border-slate-800 bg-slate-950/80 p-3">
                  <div class="text-[10px] uppercase text-slate-500">Bitrate</div>
                  <div class="mt-0.5 font-mono text-xs font-bold text-sky-300">
                    {{ streaming.stats().bitrateKbps }} kbps
                  </div>
                </div>
                <div class="rounded-xl border border-slate-800 bg-slate-950/80 p-3">
                  <div class="text-[10px] uppercase text-slate-500">Gamepad</div>
                  <div class="mt-0.5 font-mono text-xs font-bold text-fuchsia-300">
                    {{ streaming.stats().gamepadPacketsPerSec }} pkt/s
                  </div>
                </div>
              </div>
            }
          </div>
        </div>
      }
    </div>
  `,
})
export class SessionComponent implements OnInit {
  readonly sessionHost = inject(SessionHostService);
  readonly gamepad = inject(GamepadBridgeService);
  readonly streaming = inject(StreamingHostService);

  readonly hostName = signal("Host PC");
  readonly gameTitle = signal("Cult of the Lamb");
  readonly ttlSeconds = signal(600);
  readonly copiedKey = signal<string | null>(null);

  ngOnInit(): void {
    void this.sessionHost.initialize();
    void this.streaming.initialize();
  }

  async startSession(): Promise<void> {
    await this.sessionHost.createSession({
      hostName: this.hostName().trim() || "Host PC",
      gameTitle: this.gameTitle().trim() || "Cult of the Lamb",
      invitationTtlSeconds: this.ttlSeconds(),
    });
  }

  async copyText(text: string, key: string): Promise<void> {
    if (!text || typeof navigator === "undefined" || !navigator.clipboard) {
      return;
    }
    await navigator.clipboard.writeText(text).catch(() => {});
    this.copiedKey.set(key);
    setTimeout(() => {
      if (this.copiedKey() === key) {
        this.copiedKey.set(null);
      }
    }, 1800);
  }
}
