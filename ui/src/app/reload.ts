import { flushDrafts } from "../state/unsent";

export function reloadWindow(reload = () => location.reload()): void {
  flushDrafts();
  reload();
}

export function switchInternalUi(ui: "current" | "next"): void {
  localStorage.setItem("termplex.internal.ui", ui);
  reloadWindow();
}
