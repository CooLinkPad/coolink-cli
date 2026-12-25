import { Injectable, OnDestroy, computed, signal } from "@angular/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  LOG_LEVEL_PRIORITY,
  type AppLogEvent,
  type LogEntry,
  type LogLevel,
  type LogSource,
  type LogSourceFilter,
} from "../models/log.models";

const MAX_LOG_ENTRIES = 500;
const TAURI_LOG_EVENT = "colink://log";

function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

@Injectable({ providedIn: "root" })
export class LogStoreService implements OnDestroy {
  private nextId = 1;
  private unlisten: UnlistenFn | null = null;
  private listenerStarted = false;

  readonly entries = signal<LogEntry[]>([]);
  readonly minLevel = signal<LogLevel>("DEBUG");
  readonly sourceFilter = signal<LogSourceFilter>("ALL");
  readonly searchQuery = signal<string>("");
  readonly autoScroll = signal<boolean>(true);
  readonly drawerOpen = signal<boolean>(true);

  readonly filteredEntries = computed(() => {
    const minPriority = LOG_LEVEL_PRIORITY[this.minLevel()];
    const source = this.sourceFilter();
    const query = this.searchQuery().trim().toLowerCase();

    return this.entries().filter((entry) => {
      if (LOG_LEVEL_PRIORITY[entry.level] < minPriority) {
        return false;
      }
      if (source !== "ALL" && entry.source !== source) {
        return false;
      }
      if (!query) {
        return true;
      }
      const inMessage = entry.message.toLowerCase().includes(query);
      const inDetails =
        entry.details !== undefined &&
        JSON.stringify(entry.details).toLowerCase().includes(query);
      return inMessage || inDetails;
    });
  });

  readonly errorCount = computed(
    () => this.entries().filter((entry) => entry.level === "ERROR").length,
  );

  readonly warnCount = computed(
    () => this.entries().filter((entry) => entry.level === "WARN").length,
  );

  async initTauriListener(): Promise<void> {
    if (this.listenerStarted || !hasTauriRuntime()) {
      return;
    }
    this.listenerStarted = true;
    try {
      this.unlisten = await listen<AppLogEvent>(TAURI_LOG_EVENT, (event) => {
        this.pushEvent(event.payload);
      });
    } catch (error) {
      this.listenerStarted = false;
      this.add("UI", "WARN", "Nao foi possivel assinar eventos de log do Tauri.", {
        error: String(error),
      });
    }
  }

  add(
    source: LogSource,
    level: LogLevel,
    message: string,
    details?: unknown,
  ): LogEntry {
    return this.pushEvent({
      timestampMs: Date.now(),
      source,
      level,
      message,
      details,
    });
  }

  pushEvent(event: AppLogEvent): LogEntry {
    const entry: LogEntry = {
      ...event,
      id: this.nextId++,
    };

    this.entries.update((current) => {
      const next = [...current, entry];
      return next.length > MAX_LOG_ENTRIES
        ? next.slice(next.length - MAX_LOG_ENTRIES)
        : next;
    });

    return entry;
  }

  clear(): void {
    this.entries.set([]);
  }

  toggleDrawer(): void {
    this.drawerOpen.update((open) => !open);
  }

  formatTimestamp(timestampMs: number): string {
    const date = new Date(timestampMs);
    const pad = (n: number, len = 2) => String(n).padStart(len, "0");
    return `${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}.${pad(date.getMilliseconds(), 3)}`;
  }

  exportAsText(onlyFiltered = false): string {
    const list = onlyFiltered ? this.filteredEntries() : this.entries();
    return list
      .map((entry) => {
        const ts = this.formatTimestamp(entry.timestampMs);
        const details =
          entry.details !== undefined ? ` | ${JSON.stringify(entry.details)}` : "";
        return `[${ts}] [${entry.source}] [${entry.level}] ${entry.message}${details}`;
      })
      .join("\n");
  }

  async copyToClipboard(onlyFiltered = false): Promise<boolean> {
    const text = this.exportAsText(onlyFiltered);
    if (!text || typeof navigator === "undefined" || !navigator.clipboard) {
      return false;
    }
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      return false;
    }
  }

  ngOnDestroy(): void {
    this.unlisten?.();
    this.unlisten = null;
  }
}
