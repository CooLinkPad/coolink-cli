import { Routes } from "@angular/router";
import { DashboardComponent } from "./features/dashboard/dashboard.component";
import { GamepadLabComponent } from "./features/gamepad-lab/gamepad-lab.component";
import { LogsPageComponent } from "./features/logs/logs-page.component";
import { SessionComponent } from "./features/session/session.component";
import { TutorialsComponent } from "./features/tutorials/tutorials.component";

export const routes: Routes = [
  { path: "", pathMatch: "full", redirectTo: "session" },
  { path: "dashboard", component: DashboardComponent },
  { path: "session", component: SessionComponent },
  { path: "lab", component: GamepadLabComponent },
  { path: "tutorials", component: TutorialsComponent },
  { path: "logs", component: LogsPageComponent },
  { path: "**", redirectTo: "session" },
];
