import type { BackgroundFit } from "../../bindings/BackgroundFit";

const fits = {
  cover: { size: "cover", position: "center", repeat: "no-repeat" },
  contain: { size: "contain", position: "center", repeat: "no-repeat" },
  tile: { size: "auto", position: "top left", repeat: "repeat" },
  center: { size: "auto", position: "center", repeat: "no-repeat" },
} as const;

export function fit(value: BackgroundFit) {
  return fits[value];
}
