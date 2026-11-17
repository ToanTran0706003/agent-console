// `dom-accessibility-api` (a dependency of @testing-library/dom) lists its types outside its "exports" map, so TypeScript
// cannot find them. The one function a11y.test.tsx uses is declared here.
declare module "dom-accessibility-api" {
  export function computeAccessibleName(root: Element, options?: Record<string, unknown>): string;
}
