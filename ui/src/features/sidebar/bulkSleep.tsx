import { create } from "zustand";
import type { Session } from "../../bindings/Session";
import { t } from "../../i18n";
import { currentApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { resetters } from "../../state/registry";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { flash } from "../../ui/flash";
import { StopLeadDialog } from "../team/StopLeadDialog";
import { runningWorkers } from "./SessionMenu";
import { BUSY, SleepConfirm } from "./SleepConfirm";

type Source = "sidebar" | "tabs";
type Batch = {
  source: Source;
  action: "sleep" | "read";
  sessions: Session[];
  onComplete(succeeded: string[]): void;
};
type Question =
  | { batch: Batch; kind: "sleep"; runningCount: number }
  | { batch: Batch; kind: "stop"; leads: string[] };

export const useBulkSleep = create<{ question: Question | null; busy: boolean }>(() => ({ question: null, busy: false }));
resetters.push(() => useBulkSleep.setState({ question: null, busy: false }));

const hasWorkers = (id: string) => runningWorkers(useSessions.getState().byId, id).length > 0;

export function runBulk(batch: Batch): void {
  const { question, busy } = useBulkSleep.getState();
  if (question || busy) return;
  const { action, sessions } = batch;
  if (action === "read") {
    void executeBulk(batch);
    return;
  }
  const confirmRunning = useSettings.getState().settings?.general.confirm_close_running ?? SETTINGS_BLOCK_DEFAULTS.general.confirm_close_running;
  const running = sessions.filter(s => BUSY.includes(s.state));
  // The worker question already covers the lead. A different running turn still needs its Sleep confirmation.
  if (confirmRunning && running.some(s => !hasWorkers(s.id))) {
    useBulkSleep.setState({ question: { batch, kind: "sleep", runningCount: running.length } });
  } else {
    sleepAskingLeads(batch);
  }
}

function sleepAskingLeads(batch: Batch): void {
  const leads = batch.sessions.filter(s => hasWorkers(s.id)).map(s => s.id);
  if (leads.length) useBulkSleep.setState({ question: { batch, kind: "stop", leads } });
  else void executeBulk(batch);
}

async function executeBulk(batch: Batch, stopFirst = new Set<string>()): Promise<void> {
  const { action, sessions } = batch;
  const api = currentApi();
  const stopped = new Set<string>();
  // A selected worker covered by a team stop must not also get a sessionSleep request.
  const own = sessions.filter(s => !(s.team?.role === "worker" && stopFirst.has(s.team.lead_id)));
  useBulkSleep.setState({ question: null, busy: true });
  try {
    const results = await Promise.allSettled(own.map(async ({ id }) => {
      if (action === "read") {
        await api.sessionMarkRead(id);
      } else {
        if (stopFirst.has(id)) {
          await api.teamStopAll(id);
          stopped.add(id);
        }
        const slept = await api.sessionSleep(id);
        if (batch.source === "tabs" && useSessions.getState().byId[id]) useSessions.getState().upsert(slept);
      }
      return id;
    }));
    const failures = results.filter(result => result.status === "rejected");
    if (failures.length) {
      const error = describeError(failures[0]!.reason);
      flash({ ...error, title: t("sidebar.selection.failed", { n: failures.length, error: error.title }) }, { kind: "error" });
    } else if (batch.source === "sidebar") {
      flash(t(action === "sleep" ? "sidebar.selection.slept" : "sidebar.selection.markedRead", { n: sessions.length }), { kind: "success" });
    }
    const succeeded = results.flatMap(result => result.status === "fulfilled" ? [result.value] : []);
    for (const session of sessions) {
      if (session.team?.role === "worker" && stopped.has(session.team.lead_id)) succeeded.push(session.id);
    }
    batch.onComplete(succeeded);
  } finally {
    useBulkSleep.setState({ busy: false });
  }
}

/** Both entry points host the same questions, with focus restored in the surface that opened them. */
export function BulkSleepDialogs({ source }: { source: Source }) {
  const question = useBulkSleep(s => s.question?.batch.source === source ? s.question : null);
  const count = useSessions(s => question?.kind === "stop"
    ? question.leads.reduce((sum, id) => sum + runningWorkers(s.byId, id).length, 0) : 0);
  if (!question) return null;
  const close = () => {
    // The dialog also calls onClose after confirming; keep a question that replaced this one.
    if (useBulkSleep.getState().question === question) useBulkSleep.setState({ question: null });
  };
  return question.kind === "sleep"
    ? <SleepConfirm runningCount={question.runningCount} onClose={close} onConfirm={() => sleepAskingLeads(question.batch)} />
    : <StopLeadDialog n={count} onClose={close} onChoose={stopWorkers => {
      void executeBulk(question.batch, new Set(stopWorkers ? question.leads : []));
    }} />;
}
