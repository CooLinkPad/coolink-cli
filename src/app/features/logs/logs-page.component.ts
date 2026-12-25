import { Component } from "@angular/core";
import { LogsConsoleComponent } from "./logs-console.component";

@Component({
  selector: "app-logs-page",
  imports: [LogsConsoleComponent],
  template: `
    <div class="flex h-full flex-col gap-3">
      <div>
        <h1 class="text-xl font-bold text-white">Console de Logs</h1>
        <p class="text-xs text-slate-400">
          Eventos unificados em tempo real do backend Rust (driver/watchdog) e
          da interface Angular.
        </p>
      </div>

      <div
        class="min-h-0 flex-1 overflow-hidden rounded-2xl border border-slate-800"
      >
        <app-logs-console [compact]="false" />
      </div>
    </div>
  `,
})
export class LogsPageComponent {}
