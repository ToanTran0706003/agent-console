import "./background.css";
import { useBackground } from "./useBackground";

export function BackgroundLayer() {
  useBackground();
  return <div className="app-bg" aria-hidden="true" />;
}
