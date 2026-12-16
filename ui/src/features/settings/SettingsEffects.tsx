const modules = import.meta.glob<{ default: () => void }>(["./panes/*/effects.ts", "../../next/settings/panes/*/effects.ts"], { eager: true });

function Effect({ useEffectHook }: { useEffectHook: () => void }) {
  useEffectHook();
  return null;
}

/** Each package hook gets its own component, so its hook order is independent of other packages. */
export function SettingsEffects() {
  return Object.entries(modules).map(([path, module]) => <Effect key={path} useEffectHook={module.default} />);
}
