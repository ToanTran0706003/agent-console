use crate::model::{DraftFields, LedgerSection, Rejected};

pub(crate) fn heading_ticket(line: &str) -> Option<&str> {
    Some(
        line.strip_prefix("## ")?
            .split_whitespace()
            .next()?
            .trim_end_matches([':', '—', '-', '·']),
    )
}

fn section_ranges(md: &str) -> Vec<std::ops::Range<usize>> {
    let mut starts = Vec::new();
    let mut offset = 0;
    for line in md.split_inclusive('\n') {
        if line.starts_with("## ") {
            starts.push(offset);
        }
        offset += line.len();
    }
    starts
        .iter()
        .enumerate()
        .map(|(i, start)| *start..starts.get(i + 1).copied().unwrap_or(md.len()))
        .collect()
}

fn rejected_item(text: &str) -> Option<Rejected> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("none") || text.is_empty() {
        return None;
    }
    let split = [" — ", " - evidence: ", " because "]
        .iter()
        .filter_map(|sep| text.find(sep).map(|i| (i, sep.len())))
        .min_by_key(|(i, _)| *i);
    let (approach, evidence) = match split {
        Some((i, len)) => {
            let evidence = text[i + len..].trim();
            (
                &text[..i],
                Some(
                    evidence
                        .strip_prefix("evidence: ")
                        .unwrap_or(evidence)
                        .to_owned(),
                ),
            )
        }
        None => (text, None),
    };
    Some(Rejected {
        approach: approach.trim().into(),
        evidence,
    })
}

fn rejected(body: &str) -> Vec<Rejected> {
    let mut lines = body.lines();
    for line in lines.by_ref() {
        let lower = line.to_lowercase();
        if !lower.contains("tried, rejected") && !lower.contains("đã thử, không dùng") {
            continue;
        }
        let bullets: Vec<_> = lines
            .take_while(|l| l.starts_with("  - ") || l.starts_with("\t- "))
            .collect();
        if !bullets.is_empty() {
            return bullets
                .into_iter()
                .filter_map(|l| rejected_item(l.trim_start().strip_prefix("- ").unwrap_or(l)))
                .collect();
        }
        return line
            .split_once(':')
            .and_then(|(_, text)| rejected_item(&text.replace("**", "")))
            .into_iter()
            .collect();
    }
    Vec::new()
}

pub fn parse_ledger(md: &str) -> Vec<LedgerSection> {
    let md = md.replace("\r\n", "\n");
    section_ranges(&md)
        .into_iter()
        .filter_map(|range| {
            let section = &md[range];
            let (line, body) = section.split_once('\n').unwrap_or((section, ""));
            let ticket = heading_ticket(line)?;
            let last_retest = body
                .lines()
                .find(|line| line.to_lowercase().contains("retest"))
                .map(|line| {
                    let plain = line.trim().trim_start_matches("- ").replace("**", "");
                    let i = plain
                        .as_bytes()
                        .windows(6)
                        .position(|part| part.eq_ignore_ascii_case(b"retest"))
                        .unwrap_or(0);
                    plain[i + "retest".len()..].trim().to_owned()
                });
            Some(LedgerSection {
                ticket: ticket.into(),
                heading: line[3..].into(),
                body: body.into(),
                rejected: rejected(body),
                last_retest,
            })
        })
        .collect()
}

pub fn upsert_section(md: &str, ticket: &str, new_section: &str) -> String {
    let ending = if md.contains("\r\n") { "\r\n" } else { "\n" };
    let mut md = md.replace("\r\n", "\n");
    let new = new_section.replace("\r\n", "\n");
    let new = new.trim_end_matches('\n');
    if let Some(range) = section_ranges(&md).into_iter().find(|range| {
        heading_ticket(md[range.clone()].lines().next().unwrap_or("")) == Some(ticket)
    }) {
        let suffix = if range.end < md.len() { "\n\n" } else { "\n" };
        md.replace_range(range, &format!("{new}{suffix}"));
    } else {
        let previous = md.trim_end_matches('\n');
        md = if previous.is_empty() {
            new.into()
        } else {
            format!("{previous}\n\n{new}")
        };
    }
    format!("{}\n", md.trim_end_matches('\n')).replace('\n', ending)
}

pub fn render_template(template: &str, f: &DraftFields) -> String {
    let rejected = if f.rejected.is_empty() {
        "  - none".into()
    } else {
        f.rejected
            .iter()
            .map(|r| {
                format!(
                    "  - {} — evidence: {}",
                    r.approach,
                    r.evidence
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("unknown")
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let fields = [
        ("ticket", f.ticket.as_str()),
        ("title", &f.title),
        ("date", &f.date),
        ("commit", &f.commit),
        ("symptom", &f.symptom),
        ("root_cause", &f.root_cause),
        ("fix", &f.fix),
        ("tests", &f.tests),
        ("rejected", &rejected),
        ("risks", &f.risks),
    ];
    // Scan the template once: replacement values may themselves contain placeholders.
    let mut rest = template;
    let mut out = String::new();
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find('}') else { break };
        let key = &rest[1..end];
        match fields.iter().find(|(name, _)| *name == key) {
            Some((_, "")) => out.push_str(if key == "commit" { "n/a" } else { "unknown" }),
            Some((_, value)) => out.push_str(value),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::DEFAULT_LEDGER_TEMPLATE;
    use crate::model::{DraftFields, Rejected};

    const LEDGER: &str = "# Ledger\n\n## TICKET-1 — Totals off by cents\n\n- **Retest** 2026-11-10. Commit `abc123`.\n- **Tried, rejected**:\n  - round in the view — evidence: totals still differ in export\n  - none\n\n## TICKET-12: Duplicate gift line\n- **ĐÃ THỬ, KHÔNG DÙNG**: merge by product code — same bug\n";

    // S-LG-5, S-LG-6
    #[test]
    fn parses_sections_rejected_and_retest() {
        let s = parse_ledger(LEDGER);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].ticket, "TICKET-1");
        assert_eq!(
            s[0].last_retest.as_deref(),
            Some("2026-11-10. Commit `abc123`.")
        );
        assert_eq!(
            s[0].rejected,
            vec![Rejected {
                approach: "round in the view".into(),
                evidence: Some("totals still differ in export".into())
            }]
        );
        assert_eq!(s[1].ticket, "TICKET-12");
        assert_eq!(
            s[1].rejected,
            vec![Rejected {
                approach: "merge by product code".into(),
                evidence: Some("same bug".into())
            }]
        );
    }

    // S-LG-4
    #[test]
    fn upsert_does_not_match_longer_ticket() {
        let out = upsert_section(LEDGER, "TICKET-1", "## TICKET-1 — new\n\n- **Fix**: x");
        assert!(out.contains("## TICKET-1 — new"));
        assert!(!out.contains("Totals off by cents"));
        assert!(out.contains("## TICKET-12: Duplicate gift line"));
        assert!(out.starts_with("# Ledger\n"));
    }

    // S-LG-4
    #[test]
    fn upsert_appends_new_ticket_with_one_blank_line() {
        assert_eq!(
            upsert_section("# Ledger\n", "TICKET-5", "## TICKET-5 — a"),
            "# Ledger\n\n## TICKET-5 — a\n"
        );
        assert_eq!(
            upsert_section("", "TICKET-5", "## TICKET-5 — a"),
            "## TICKET-5 — a\n"
        );
    }

    #[test]
    fn upsert_preserves_crlf() {
        let crlf = LEDGER.replace('\n', "\r\n");
        let out = upsert_section(&crlf, "TICKET-12", "## TICKET-12 — b\n- x");
        assert!(!out.replace("\r\n", "").contains('\n'));
        assert!(out.ends_with("\r\n"));
    }

    #[test]
    fn render_template_fills_placeholders_and_rejected_list() {
        let f = DraftFields {
            ticket: "TICKET-12".into(),
            title: "Gift line".into(),
            date: "2026-11-16".into(),
            commit: "".into(),
            rejected: vec![Rejected {
                approach: "A".into(),
                evidence: Some("B".into()),
            }],
            ..Default::default()
        };
        let out = render_template(DEFAULT_LEDGER_TEMPLATE, &f);
        assert!(out.starts_with("## TICKET-12 — Gift line\n"));
        assert!(out.contains("Commit `n/a`"));
        assert!(out.contains("- **Symptom**: unknown"));
        assert!(out.contains("  - A — evidence: B"));
        assert_eq!(parse_ledger(&out)[0].rejected.len(), 1);
    }

    #[test]
    fn template_values_are_verbatim_and_unknown_tokens_stay() {
        let f = DraftFields {
            title: "{fix}".into(),
            fix: "done".into(),
            ..Default::default()
        };
        assert_eq!(
            render_template("{title} {fix} {other}", &f),
            "{fix} done {other}"
        );
    }
}
