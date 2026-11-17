pub mod draft;
pub mod file;
pub mod service;
pub mod ticket;

pub const DEFAULT_LEDGER_TEMPLATE: &str = "## {ticket} — {title}\n\n- **Retest** {date}. Commit `{commit}`.\n- **Symptom**: {symptom}\n- **Root cause**: {root_cause}\n- **Fix**: {fix}\n- **Tests**: {tests}\n- **Tried, rejected**:\n{rejected}\n- **Open risks / not proven**: {risks}\n";
