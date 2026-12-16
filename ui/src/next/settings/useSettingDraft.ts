import { useEffect, useRef, useState } from "react";

export function useSettingDraft(value: string, preserve = true) {
  const [draft, setDraft] = useState(value);
  const [conflict, setConflict] = useState(false);
  const previous = useRef(value);
  const writing = useRef(false);
  const expected = useRef<string | null>(null);
  useEffect(() => {
    if (value === previous.current) return;
    const wasSaved = previous.current;
    previous.current = value;
    const ownWrite = value === expected.current;
    expected.current = null;
    if (!preserve || draft === wasSaved || draft === value || ownWrite) {
      if (!preserve || draft === wasSaved) setDraft(value);
      setConflict(false);
    } else {
      setConflict(true);
    }
  }, [draft, preserve, value]);
  function reset() {
    setDraft(value);
    setConflict(false);
  }
  async function commit(next: string, save: () => Promise<boolean>) {
    if (writing.current || conflict || next === value) return;
    writing.current = true;
    expected.current = next;
    try { if (!await save()) expected.current = null; }
    catch (error) { expected.current = null; throw error; }
    finally { writing.current = false; }
  }
  return { draft, setDraft, conflict, reset, commit, dirty: draft !== value };
}
