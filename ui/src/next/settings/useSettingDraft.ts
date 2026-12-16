import { useEffect, useRef, useState } from "react";

export function useSettingDraft(value: string) {
  const [draft, setDraft] = useState(value);
  const [conflict, setConflict] = useState(false);
  const previous = useRef(value);
  const writing = useRef<string | null>(null);
  useEffect(() => {
    if (value === previous.current) return;
    const wasSaved = previous.current;
    previous.current = value;
    if (draft === wasSaved || draft === value || value === writing.current) {
      if (draft === wasSaved) setDraft(value);
      setConflict(false);
    } else {
      setConflict(true);
    }
  }, [draft, value]);
  function reset() {
    setDraft(value);
    setConflict(false);
  }
  async function commit(next: string, save: () => Promise<boolean>) {
    if (writing.current !== null || conflict || next === value) return;
    writing.current = next;
    try { await save(); }
    finally { writing.current = null; }
  }
  return { draft, setDraft, conflict, reset, commit, dirty: draft !== value };
}
