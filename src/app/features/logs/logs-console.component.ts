import {
  Component,
  ElementRef,
  effect,
  inject,
  input,
  signal,
  viewChild,
} from "@angular/core";
import { FormsModule } from "@angular/forms";
import {
  type LogLevel,
  type LogSource,
  type LogSourceFilter,
} from "../../core/models/log.models";
import { LogStoreService } from "../../core/services/log-store.service";

@Component({
  selector: "app-logs-console",
  imports: [FormsModule],
  template: `
    <div class="flex h-full flex-col bg-slate-950/80">
      <!-- Toolbar -->
      <div
        class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800/80 px-3 py-2"
      >
        <div class="flex flex-wrap items-center gap-1.5">
          @for (src of sources; track src) {
            <button
              type="button"
              (click)="logs.sourceFilter.set(src)"
              class="rounded-md px-2 py-1 text-[11px] font-semibold tracking-wide transition cursor-pointer"
              [class]="
                logs.sourceFilter() === src
                  ? 'bg-indigo-600 text-white shadow-sm'
                  : 'bg-slate-900 text-slate-400 hover:bg-slate-800 hover:text-slate-200'
              "
            >
              {{ src }}
            </button>
          }

          <select
            [ngModel]="logs.minLevel()"
            (ngModelChange)="logs.minLevel.set($event)"
            class="ml-1 rounded-md border border-slate-800 bg-slate-900 px-2 py-1 text-xs text-slate-200 focus:border-indigo-500 focus:outline-none"
          >
            @for (lvl of levels; track lvl) {
              <option [value]="lvl">Min: {{ lvl }}</option>
            }
          </select>

          <input
            type="text"
            [ngModel]="logs.searchQuery()"
            (ngModelChange)="logs.searchQuery.set($event)"
            placeholder="Filtrar texto ou payload..."
            class="w-44 rounded-md border border-slate-800 bg-slate-900 px-2.5 py-1 text-xs text-slate-200 placeholder:text-slate-500 focus:border-indigo-500 focus:outline-none sm:w-56"
          />
        </div>

        <div class="flex items-center gap-2">
          <label
            class="flex items-center gap-1.5 text-xs text-slate-400 cursor-pointer select-none"
          >
            <input
              type="checkbox"
              [ngModel]="logs.autoScroll()"
              (ngModelChange)="logs.autoScroll.set($event)"
              class="accent-indigo-500 rounded"
            />
            Auto-scroll
          </label>

          <button
            type="button"
            (click)="copyLogs()"
            class="rounded-md border border-slate-700 bg-slate-900 px-2.5 py-1 text-xs font-medium text-slate-200 transition hover:bg-slate-800 cursor-pointer"
          >
            {{ copied() ? "Copiado!" : "Copiar" }}
          </button>

          <button
            type="button"
            (click)="logs.clear()"
            class="rounded-md border border-slate-800 bg-slate-900 px-2.5 py-1 text-xs font-medium text-slate-400 transition hover:border-rose-500/40 hover:text-rose-300 cursor-pointer"
          >
            Limpar
          </button>
        </div>
      </div>

      <!-- Log Stream -->
      <div
        #scrollContainer
        class="flex-1 overflow-y-auto font-mono text-xs divide-y divide-slate-900/80"
        [class.p-2]="compact()"
        [class.p-3]="!compact()"
      >
        @if (logs.filteredEntries().length === 0) {
          <div
            class="flex h-full min-h-20 items-center justify-center text-slate-500"
          >
            Nenhum evento de log corresponde aos filtros atuais.
          </div>
        } @else {
          @for (entry of logs.filteredEntries(); track entry.id) {
            <div
              class="flex flex-wrap items-start gap-2 py-1.5 px-1.5 hover:bg-slate-900/70 rounded"
            >
              <span class="shrink-0 text-slate-500">
                {{ logs.formatTimestamp(entry.timestampMs) }}
              </span>
              <span
                class="shrink-0 rounded px-1.5 py-0.5 text-[10px] font-bold tracking-wider"
                [class]="sourceBadgeClass(entry.source)"
              >
                {{ entry.source }}
              </span>
              <span
                class="shrink-0 rounded px-1.5 py-0.5 text-[10px] font-bold"
                [class]="levelBadgeClass(entry.level)"
              >
                {{ entry.level }}
              </span>
              <span class="min-w-0 flex-1 break-words text-slate-200">
                {{ entry.message }}
                @if (entry.details !== undefined) {
                  <span
                    class="ml-1.5 inline-block rounded bg-slate-900 px-1.5 py-0.5 text-[11px] text-slate-400"
                  >
                    {{ formatDetails(entry.details) }}
                  </span>
                }
              </span>
            </div>
          }
        }
      </div>
    </div>
  `,
})
export class LogsConsoleComponent {
  readonly compact = input<boolean>(false);
  readonly logs = inject(LogStoreService);
  readonly copied = signal(false);

  private readonly scrollContainer =
    viewChild<ElementRef<HTMLDivElement>>("scrollContainer");

  readonly sources: LogSourceFilter[] = [
    "ALL",
    "RUST",
    "DRIVER",
    "WATCHDOG",
    "NETWORK",
    "STREAMING",
    "UI",
  ];
  readonly levels: LogLevel[] = ["DEBUG", "INFO", "SUCCESS", "WARN", "ERROR"];

  constructor() {
    effect(() => {
      const count = this.logs.filteredEntries().length;
      if (count > 0 && this.logs.autoScroll()) {
        queueMicrotask(() => {
          const el = this.scrollContainer()?.nativeElement;
          if (el) {
            el.scrollTop = el.scrollHeight;
          }
        });
      }
    });
  }

  async copyLogs(): Promise<void> {
    const ok = await this.logs.copyToClipboard(true);
    if (ok) {
      this.copied.set(true);
      setTimeout(() => this.copied.set(false), 1800);
    }
  }

  formatDetails(details: unknown): string {
    try {
      return JSON.stringify(details);
    } catch {
      return String(details);
    }
  }

  sourceBadgeClass(source: LogSource): string {
    switch (source) {
      case "RUST":
        return "bg-indigo-500/20 text-indigo-300 border border-indigo-500/30";
      case "DRIVER":
        return "bg-cyan-500/20 text-cyan-300 border border-cyan-500/30";
      case "WATCHDOG":
        return "bg-amber-500/20 text-amber-300 border border-amber-500/30";
      case "NETWORK":
        return "bg-emerald-500/20 text-emerald-300 border border-emerald-500/30";
      case "STREAMING":
        return "bg-fuchsia-500/20 text-fuchsia-300 border border-fuchsia-500/30";
      case "UI":
        return "bg-slate-700/60 text-slate-300 border border-slate-600/40";
    }
  }

  levelBadgeClass(level: LogLevel): string {
    switch (level) {
      case "DEBUG":
        return "bg-slate-800 text-slate-400";
      case "INFO":
        return "bg-sky-500/15 text-sky-300";
      case "SUCCESS":
        return "bg-emerald-500/20 text-emerald-300";
      case "WARN":
        return "bg-amber-500/20 text-amber-300";
      case "ERROR":
        return "bg-rose-500/20 text-rose-300";
    }
  }
}
