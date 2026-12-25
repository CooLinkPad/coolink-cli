import { TestBed } from "@angular/core/testing";
import { LogStoreService } from "./log-store.service";

describe("LogStoreService", () => {
  let store: LogStoreService;

  beforeEach(() => {
    TestBed.configureTestingModule({});
    store = TestBed.inject(LogStoreService);
  });

  it("filters entries by minimum level, source, and search query", () => {
    store.add("UI", "DEBUG", "Botao A pressionado");
    store.add("DRIVER", "SUCCESS", "Controle conectado no Slot 1");
    store.add("WATCHDOG", "WARN", "Timeout de 400ms disparado");
    store.add("RUST", "ERROR", "Driver ausente", { code: "BusNotFound" });

    expect(store.filteredEntries().length).toBe(4);
    expect(store.warnCount()).toBe(1);
    expect(store.errorCount()).toBe(1);

    store.minLevel.set("WARN");
    expect(store.filteredEntries().map((e) => e.level)).toEqual([
      "WARN",
      "ERROR",
    ]);

    store.sourceFilter.set("WATCHDOG");
    expect(store.filteredEntries().length).toBe(1);

    store.sourceFilter.set("ALL");
    store.minLevel.set("DEBUG");
    store.searchQuery.set("BusNotFound");
    expect(store.filteredEntries().length).toBe(1);
    expect(store.filteredEntries()[0].source).toBe("RUST");
  });

  it("caps stored entries at 500 items and exports formatted text", () => {
    for (let i = 1; i <= 520; i++) {
      store.add("UI", "INFO", `Evento ${i}`);
    }

    expect(store.entries().length).toBe(500);
    expect(store.entries()[0].message).toBe("Evento 21");
    expect(store.exportAsText()).toContain("[UI] [INFO] Evento 520");

    store.clear();
    expect(store.entries().length).toBe(0);
  });
});
