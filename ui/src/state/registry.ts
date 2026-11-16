/** Every store pushes its `reset` here when its module loads; `renderWithApi` runs them all before a test renders. */
export const resetters: (() => void)[] = [];
