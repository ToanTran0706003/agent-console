export const DETAILS_W = 340, MAIN_MIN = 760;

export function detailsOverlays(windowWidth: number, sidebarWidth: number): boolean {
  return windowWidth - sidebarWidth - DETAILS_W < MAIN_MIN;
}
