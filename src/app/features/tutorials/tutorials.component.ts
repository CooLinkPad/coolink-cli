import { Component, signal } from "@angular/core";
import { RouterLink } from "@angular/router";

type GuideTab = "cotl" | "joycpl" | "watchdog" | "roadmap";

@Component({
  selector: "app-tutorials",
  imports: [RouterLink],
  template: `
    <div class="space-y-5">
      <div>
        <h1 class="text-xl font-bold text-white">Tutoriais & Guias Rapidos</h1>
        <p class="text-xs text-slate-400">
          Passo a passo pratico para testar o controle virtual no Windows e no
          Cult of the Lamb sem depender da documentacao externa.
        </p>
      </div>

      <!-- Tabs -->
      <div class="flex flex-wrap gap-2 border-b border-slate-800 pb-3">
        @for (t of tabs; track t.id) {
          <button
            type="button"
            (click)="activeTab.set(t.id)"
            class="rounded-lg px-3.5 py-2 text-xs font-semibold transition cursor-pointer"
            [class]="
              activeTab() === t.id
                ? 'bg-indigo-600 text-white shadow'
                : 'bg-slate-900 text-slate-400 hover:bg-slate-800 hover:text-slate-200'
            "
          >
            {{ t.label }}
          </button>
        }
      </div>

      @switch (activeTab()) {
        @case ("cotl") {
          <div class="space-y-4 rounded-2xl border border-slate-800 bg-slate-900/70 p-5">
            <h2 class="text-base font-bold text-white">
              Testando no Cult of the Lamb (Co-op Local)
            </h2>
            <p class="text-xs text-slate-300 leading-relaxed">
              O <strong>Cult of the Lamb</strong> suporta tanto
              <strong>Teclado + 1 Controle</strong> quanto
              <strong>2 Controles simultaneos</strong>. O importante e a ordem em
              que os controles sao conectados no Windows (XInput).
            </p>

            <ol class="space-y-3 text-xs text-slate-300 list-decimal pl-5">
              <li>
                <strong>Defina o modo janela sem bordas (Borderless):</strong>
                nas configuracoes de video do jogo, prefira <em>Borderless
                Windowed</em> para facilitar Alt+Tab nos testes e a captura de
                tela da Fase 0.4.
              </li>
              <li>
                <strong>Ordem dos controles (para 2 controles):</strong> ligue e
                conecte seu <strong>controle fisico XInput primeiro</strong>
                (Slot 0 = Jogador 1). So depois clique em
                <em>Conectar Controle Virtual</em> aqui no CoLink para ele
                assumir o <strong>Slot 1 = Jogador 2</strong>.
              </li>
              <li>
                <strong>Use o Delay de Foco (3s ou 5s):</strong> no
                <a routerLink="/lab" class="text-indigo-400 underline">
                  Laboratorio de Controle
                </a>, selecione <strong>Delay = 3s</strong>, clique em
                <em>Entrar como Jogador 2 (Start + A)</em> e de
                <kbd class="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[11px]">Alt+Tab</kbd>
                para a janela do jogo antes da contagem terminar.
              </li>
              <li>
                <strong>Tela "Summon The Co-op Goat":</strong> pause o jogo e
                escolha <em>Add Co-op Player</em>. Atribua seu teclado ou
                controle 1 ao Cordeiro e o controle virtual ao Bode.
              </li>
            </ol>
          </div>
        }

        @case ("joycpl") {
          <div class="space-y-4 rounded-2xl border border-slate-800 bg-slate-900/70 p-5">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <h2 class="text-base font-bold text-white">
                Validar no Painel de Controles do Windows (joy.cpl)
              </h2>
              <button
                type="button"
                (click)="copyJoyCpl()"
                class="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-slate-800 cursor-pointer"
              >
                {{ copiedJoyCpl() ? "Copiado: joy.cpl" : "Copiar 'joy.cpl'" }}
              </button>
            </div>

            <ol class="space-y-3 text-xs text-slate-300 list-decimal pl-5">
              <li>
                Pressione
                <kbd class="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[11px]">Win + R</kbd>,
                digite <code class="text-emerald-300">joy.cpl</code> e aperte Enter.
              </li>
              <li>
                No CoLink, clique em <strong>Conectar Controle Virtual</strong>.
                Um novo item <strong>Controller (XBOX 360 For Windows)</strong>
                aparecera na lista imediatamente.
              </li>
              <li>
                Clique duas vezes nele (ou em <strong>Propriedades</strong>) e
                teste botoes, D-Pad, analogicos e gatilhos no
                <a routerLink="/lab" class="text-indigo-400 underline">
                  Laboratorio de Controle
                </a>.
              </li>
              <li>
                Ao clicar em <strong>Desconectar</strong> (ou fechar a janela do
                CoLink), o controle virtual deve desaparecer da lista na hora.
              </li>
            </ol>
          </div>
        }

        @case ("watchdog") {
          <div class="space-y-4 rounded-2xl border border-slate-800 bg-slate-900/70 p-5">
            <h2 class="text-base font-bold text-white">
              Como o Watchdog evita botoes presos
            </h2>
            <p class="text-xs text-slate-300 leading-relaxed">
              Quando o convidado estiver jogando pelo celular (Wi-Fi/4G via
              Tailscale), a conexao pode oscilar no exato instante em que um
              botao ou analogico esta pressionado.
            </p>
            <div class="grid grid-cols-1 gap-3 md:grid-cols-2 text-xs">
              <div class="rounded-xl border border-slate-800 bg-slate-950/70 p-3.5 space-y-1">
                <div class="font-bold text-indigo-300">Heartbeat (120ms)</div>
                <p class="text-slate-400">
                  Enquanto algum botao, analogico ou gatilho estiver ativo, o
                  cliente reenvia o snapshot completo com <code>sequence</code>
                  crescente a cada 120ms.
                </p>
              </div>
              <div class="rounded-xl border border-slate-800 bg-slate-950/70 p-3.5 space-y-1">
                <div class="font-bold text-amber-300">Watchdog Rust (400ms)</div>
                <p class="text-slate-400">
                  Se passarem 400ms sem novo pacote valido, o backend Rust chama
                  <code>release_all()</code> automaticamente (com retry contra
                  <code>TargetNotReady</code>) e emite um log <code>[WATCHDOG]</code>.
                </p>
              </div>
            </div>
          </div>
        }

        @case ("roadmap") {
          <div class="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/70 p-5">
            <h2 class="text-base font-bold text-white">Roadmap CoLink</h2>
            <div class="space-y-2 text-xs">
              @for (phase of roadmap; track phase.id) {
                <div
                  class="flex items-start justify-between gap-3 rounded-xl border border-slate-800 bg-slate-950/70 p-3"
                >
                  <div>
                    <div class="font-bold text-slate-100">
                      {{ phase.id }} — {{ phase.title }}
                    </div>
                    <div class="mt-0.5 text-slate-400">{{ phase.desc }}</div>
                  </div>
                  <span
                    class="shrink-0 rounded-full px-2 py-0.5 text-[10px] font-bold"
                    [class]="
                      phase.done
                        ? 'bg-emerald-500/20 text-emerald-300'
                        : phase.current
                          ? 'bg-indigo-500/20 text-indigo-300'
                          : 'bg-slate-800 text-slate-400'
                    "
                  >
                    {{
                      phase.done
                        ? "CONCLUIDA"
                        : phase.current
                          ? "EM VALIDACAO"
                          : "PROXIMA"
                    }}
                  </span>
                </div>
              }
            </div>
          </div>
        }
      }
    </div>
  `,
})
export class TutorialsComponent {
  readonly activeTab = signal<GuideTab>("cotl");
  readonly copiedJoyCpl = signal(false);

  readonly tabs: { id: GuideTab; label: string }[] = [
    { id: "cotl", label: "Cult of the Lamb" },
    { id: "joycpl", label: "Windows (joy.cpl)" },
    { id: "watchdog", label: "Watchdog & Seguranca" },
    { id: "roadmap", label: "Roadmap" },
  ];

  readonly roadmap = [
    {
      id: "Fase 0.1",
      title: "Gamepad Virtual + Lab Desktop",
      desc: "ViGEmBus via vigem-rust, watchdog 400ms, controle fino e logs em tempo real.",
      done: false,
      current: true,
    },
    {
      id: "Fase 0.2",
      title: "Salas, Convites e Tailscale Serve",
      desc: "API Express (usecases/routes) + @raymondfox/ts-toolbox + acesso HTTPS do celular.",
      done: false,
      current: false,
    },
    {
      id: "Fase 0.3",
      title: "Controle Remoto via WebRTC DataChannel",
      desc: "Gamepad multitouch no coolink-web enviando GamepadState direto para o Rust.",
      done: false,
      current: false,
    },
    {
      id: "Fase 0.4",
      title: "Captura Nativa + Streaming Video/Audio",
      desc: "WGC/DXGI + Media Foundation H.264 HW + WASAPI/Opus em baixa latencia.",
      done: false,
      current: false,
    },
    {
      id: "Fase 0.5",
      title: "Telemetria, Ajustes e Instalador Windows",
      desc: "Seletor de janela, metricas ao vivo, CSP restritiva e instalador Tauri.",
      done: false,
      current: false,
    },
  ];

  async copyJoyCpl(): Promise<void> {
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      await navigator.clipboard.writeText("joy.cpl").catch(() => {});
      this.copiedJoyCpl.set(true);
      setTimeout(() => this.copiedJoyCpl.set(false), 1800);
    }
  }
}
