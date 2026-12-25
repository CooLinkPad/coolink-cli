import { Component, OnInit, inject } from "@angular/core";
import { RouterLink, RouterLinkActive, RouterOutlet } from "@angular/router";
import { GamepadBridgeService } from "./core/services/gamepad-bridge.service";
import { LogStoreService } from "./core/services/log-store.service";
import { SessionHostService } from "./core/services/session-host.service";
import { LogsConsoleComponent } from "./features/logs/logs-console.component";
import { SignalingSocketService } from "./services/signaling-socket.service";

@Component({
  selector: "app-root",
  imports: [
    RouterOutlet,
    RouterLink,
    RouterLinkActive,
    LogsConsoleComponent,
  ],
  templateUrl: "./app.component.html",
  styleUrl: "./app.component.css",
})
export class AppComponent implements OnInit {
  protected readonly signaling = inject(SignalingSocketService);
  protected readonly gamepad = inject(GamepadBridgeService);
  protected readonly sessionHost = inject(SessionHostService);
  protected readonly logs = inject(LogStoreService);

  ngOnInit(): void {
    void this.gamepad.initialize();
    void this.sessionHost.initialize();
  }
}
