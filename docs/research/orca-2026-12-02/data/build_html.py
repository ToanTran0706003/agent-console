"""Build the offline Vietnamese research dossier from the pinned Markdown and gap data."""

import argparse
from collections import Counter
from html import escape
from html.parser import HTMLParser
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
from urllib.parse import quote, unquote, urlsplit

import markdown
from markdown.extensions.toc import slugify


ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / 'reports' / 'ORCA_TERMPLEX.html'
ORCA = '5c723d9c7a6fa450a5903b1e208f5f2cf89199fe'
TERMPLEX = '6343fa613ba896f1443e2416b857a119e5cc92f1'
TERM_ROOT = ROOT.parent / 'agent-console'
TERM_REPO = f'https://github.com/ToanTran0706003/agent-console/blob/{TERMPLEX}/'

REPORTS = [
    ('baseline', '01_termplex_baseline.md', 'Baseline Termplex'),
    ('external', '02_orca_external.md', 'Tài liệu và tính năng Orca'),
    ('releases', '03_orca_releases.md', 'Lịch sử phát hành Orca'),
    ('architecture', '04_orca_architecture.md', 'Kiến trúc và cơ chế Orca'),
    ('orca-ui', '05_orca_ui_layout.md', 'Giao diện và bố cục Orca'),
    ('history', '06_orca_history.md', 'Issues, PR và quyết định Orca'),
    ('termplex-audit', '07_termplex_audit.md', 'Audit Termplex'),
    ('gap-report', '08_gap_list.md', 'Toàn bộ ma trận gap'),
    ('comparison', '09_comparison.md', 'Đối chiếu luồng và kiến trúc'),
    ('quality', '10_security_reliability_perf.md', 'Bảo mật, độ tin cậy và hiệu năng'),
    ('roadmap', '11_strategy_roadmap.md', 'Chiến lược và roadmap'),
]
FINAL = ('verdict', ROOT / 'reports' / 'FINAL_REPORT.md', 'Kết luận kỹ thuật và phạm vi nghiên cứu')
APPENDICES = [
    ('orca-shell', ROOT / 'screens' / 'orca_layout.md', 'Sơ đồ Orca'),
    ('termplex-shell', ROOT / 'screens' / 'termplex_layout.md', 'Sơ đồ Termplex'),
    ('termplex-ui', ROOT / 'notes' / 'termplex_ui.md', 'Ghi chú giao diện Termplex'),
]
REPORT_DOCUMENTS = [(anchor, ROOT / 'reports' / name, title) for anchor, name, title in REPORTS]
ANCHORS = {path.resolve(): anchor for anchor, path, _ in [FINAL, *REPORT_DOCUMENTS, *APPENDICES]}


class ReportHTML(HTMLParser):
    """Render the Markdown subset and keep research inputs inert."""

    tags = set('a abbr b blockquote br caption code dd del details div dl dt em h1 h2 h3 h4 h5 h6 hr i kbd li ol p pre s samp small span strong sub summary sup table tbody td th thead tr ul var'.split())
    void = {'br', 'hr', 'img'}

    def __init__(self, source, anchor):
        super().__init__(convert_charrefs=False)
        self.source = source
        self.anchor = anchor
        self.output = []

    def target(self, value):
        url = urlsplit(value)
        if url.scheme:
            return value if url.scheme in ('http', 'https') and url.hostname else None
        if url.netloc or url.query:
            return None
        fragment = unquote(url.fragment)
        embedded_fragment = '--' + quote(slugify(fragment, '-')) if fragment else ''
        if not url.path:
            return f'#{self.anchor}{embedded_fragment}' if fragment else None
        path = (self.source.parent / unquote(url.path)).resolve()
        if path in ANCHORS and path.is_file():
            anchor = ANCHORS[path]
            return f'#{anchor}{embedded_fragment}'
        if path.is_relative_to(TERM_ROOT / 'docs' / 'design' / 'audit'):
            return TERM_REPO + quote(path.relative_to(TERM_ROOT).as_posix(), safe='/')
        if not any(path.is_relative_to(root) for root in (ROOT, TERM_ROOT)):
            return None
        relative = Path(os.path.relpath(path, OUTPUT.parent)).as_posix()
        return quote(relative, safe='/') + (f'#{quote(fragment)}' if fragment else '')

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == 'img':
            label = escape(attrs.get('alt') or 'Hình tham chiếu')
            href = self.target(attrs.get('src') or '')
            if href:
                self.output.append(f'<a class="media-reference" href="{escape(href, quote=True)}">{label}</a>')
            else:
                self.output.append(label)
            return
        if tag not in self.tags:
            self.output.append(escape(self.get_starttag_text()))
            return
        if tag == 'table':
            self.output.append('<div class="table-scroll" tabindex="0" role="region" aria-label="Bảng dữ liệu">')
        kept = {}
        if tag == 'a' and (href := self.target(attrs.get('href') or '')):
            kept['href'] = href
        if tag in {'ol', 'td', 'th'}:
            for attr in ('start', 'rowspan', 'colspan'):
                if (attrs.get(attr) or '').isdigit():
                    kept[attr] = attrs[attr]
        if tag == 'th':
            kept['scope'] = 'col'
        if attrs.get('id'):
            kept['id'] = f'{self.anchor}--{attrs["id"]}'
        if attrs.get('title'):
            kept['title'] = attrs['title']
        suffix = ''.join(f' {key}="{escape(value, quote=True)}"' for key, value in kept.items())
        self.output.append(f'<{tag}{suffix}>')

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)
        if tag not in self.void:
            self.handle_endtag(tag)

    def handle_endtag(self, tag):
        if tag not in self.void:
            self.output.append(f'</{tag}>' if tag in self.tags else escape(f'</{tag}>'))
        if tag == 'table':
            self.output.append('</div>')

    def handle_data(self, data):
        self.output.append(escape(data, quote=False))

    def handle_entityref(self, name):
        self.output.append(f'&{name};')

    def handle_charref(self, name):
        self.output.append(f'&#{name};')


def render_markdown(text, source, anchor):
    parser = ReportHTML(source, anchor)
    parser.feed(markdown.markdown(text, extensions=['fenced_code', 'tables', 'toc', 'sane_lists']))
    parser.close()
    return ''.join(parser.output)


def report_sheet(anchor, title, content, expanded=False):
    open_attr = ' open' if expanded else ''
    return f'''<details class="report-sheet" id="{anchor}"{open_attr}>
<summary><span>{escape(title)}</span></summary>
<article class="prose">{content}</article>
</details>'''


def render_document(anchor, path, title):
    if not path.is_file():
        return ''
    content = render_markdown(path.read_text(encoding='utf-8-sig'), path, anchor)
    return report_sheet(anchor, title, content)


def render_verdict():
    anchor, path, title = FINAL
    if not path.is_file():
        return '<p class="empty" id="verdict">Kết luận đang được tổng hợp.</p>'
    content = render_markdown(path.read_text(encoding='utf-8-sig'), path, anchor)
    headings = list(re.finditer(r'<h2 id="verdict--([^"]+)">', content))
    for current, following in zip(headings, headings[1:]):
        if re.search(r'executive-summary|tom-tat', current[1]):
            begin, end = current.start(), following.start()
            remainder = content[:begin] + content[end:]
            return f'''<div id="verdict"><article class="prose verdict-overview">{content[begin:end]}</article>
{report_sheet('verdict-details', title, remainder)}</div>'''
    return report_sheet(anchor, title, content, expanded=True)


def gap_rows(path):
    if not path.is_file():
        return []
    data = json.loads(path.read_text(encoding='utf-8-sig'))
    rows = data['rows'] if isinstance(data, dict) else data
    if not isinstance(rows, list):
        raise ValueError('gap_analysis.json must contain a list or a rows list')
    if isinstance(data, dict):
        if ('count' in data and data['count'] != len(rows)
                or data.get('orca_sha', ORCA) != ORCA or data.get('termplex_sha', TERMPLEX) != TERMPLEX):
            raise ValueError(f'Pin or count mismatch in {path.name}')
    counts = Counter(row['id'] for row in rows)
    if len(counts) != len(rows) or any(not re.fullmatch(r'OC-\d+', key) for key in counts):
        raise ValueError('Gap rows must have unique OC IDs')
    return rows


def field_text(value):
    if value is None:
        return ''
    if isinstance(value, list):
        return ', '.join(filter(None, map(field_text, value)))
    if isinstance(value, dict):
        return ', '.join(f'{key} {field_text(item)}' for key, item in value.items())
    return str(value).strip()


def detail_value(value, source, anchor):
    if isinstance(value, list):
        if not value:
            return '<p>—</p>'
        return '<ul>' + ''.join(f'<li>{detail_value(item, source, anchor)}</li>' for item in value) + '</ul>'
    if isinstance(value, dict):
        return '<dl>' + ''.join(f'<dt>{escape(key)}</dt><dd>{detail_value(item, source, anchor)}</dd>' for key, item in value.items()) + '</dl>'
    text = field_text(value)
    if re.fullmatch(r'https?://\S+', text):
        text = f'<{text}>'
    return render_markdown(text, source, anchor) if text else '<p>—</p>'


def filter_options(name, values, sort_key=None):
    options = '<option value="">Tất cả</option>'
    for value in sorted(set(filter(None, values)), key=sort_key or str.casefold):
        safe = escape(value, quote=True)
        options += f'<option value="{safe}">{safe}</option>'
    return f'<label class="filter-field"><span>{name}</span><select>{options}</select></label>'


def status_style(status):
    key = status.upper().replace('_', ' ')
    if any(word in key for word in ('MISSING', 'THIẾU', 'ABSENT', 'NO MATCH')):
        return 'needs'
    if any(word in key for word in ('PARTIAL', 'MỘT PHẦN', 'DIFFERENT', 'UNKNOWN', 'UNVERIFIED')):
        return 'pending'
    return 'neutral'


def render_gap_explorer(rows):
    if not rows:
        return '<p class="empty">Ma trận gap đang được tổng hợp.</p>'
    source = ROOT / 'reports' / '08_gap_list.md'
    classifications = []
    entries = []
    for row in rows:
        key = row['id']
        sid = field_text(row.get('sid'))
        sids = re.findall(r'\bS\d+\b', sid.upper())
        group = field_text(row.get('group'))
        status = field_text(row.get('status'))
        evidence = field_text(row.get('comparison_evidence_label') or row.get('evidence_label'))
        verification = field_text(row.get('verification'))
        evidence = ' · '.join(dict.fromkeys(filter(None, [evidence, verification])))
        grades = re.findall(r'\b(?:UNVERIFIED|VERIFIED|INFERRED|UNKNOWN|STATIC|TEST|RUNTIME)\b', evidence.upper()) or ([evidence] if evidence else [])
        classifications.append((sids, status, group, grades))
        attrs = ' '.join(f'data-{name}="{escape(value, quote=True)}"' for name, value in [('sid', '|'.join(sids)), ('status', status), ('group', group), ('evidence', '|'.join(grades))])
        details = ''.join(f'<dt>{label}</dt><dd>{detail_value(row.get(field), source, key)}</dd>'
                          for field, label in [
                              ('orca_evidence', 'Bằng chứng Orca'), ('termplex_evidence', 'Bằng chứng Termplex'),
                              ('source_doc', 'Tài liệu nguồn'), ('evidence_label', 'Mức bằng chứng Orca'),
                              ('comparison_evidence_label', 'Mức bằng chứng đối chiếu'), ('verification', 'Cách xác minh'),
                              ('confidence', 'Độ tin cậy'), ('impact', 'Ảnh hưởng'), ('impact_reason', 'Lý do đánh giá ảnh hưởng'),
                              ('negative_query', 'Truy vấn kiểm tra sự vắng mặt'), ('notes', 'Ghi chú'),
                              ('decision', 'Quyết định'), ('recommendation_reason', 'Cơ sở đề xuất'),
                          ] if field_text(row.get(field)))
        entries.append(f'''<li class="gap-row" {attrs}>
<details id="{key}"><summary class="gap-summary">
<span class="gap-identity">{escape(key)} <small>{escape(sid)}</small></span>
<span class="gap-capability">{escape(field_text(row.get('name')))}<small>{escape(group)}</small></span>
<span class="gap-state {status_style(status)}">{escape(status or 'UNKNOWN')}</span>
<span class="gap-evidence">{escape(evidence or '—')}</span>
</summary><dl class="gap-detail prose">{details}</dl></details></li>''')
    selectors = ''.join([
        filter_options('S-ID', [sid for sids, _, _, _ in classifications for sid in sids], lambda sid: int(sid[1:])),
        filter_options('Trạng thái', [status for _, status, _, _ in classifications]),
        filter_options('Nhóm', [group for _, _, group, _ in classifications]),
        filter_options('Bằng chứng', [grade for _, _, _, grades in classifications for grade in grades]),
    ])
    counts = Counter(status or 'UNKNOWN' for _, status, _, _ in classifications)
    totals = ''.join(f'<div><dt>{escape(status)}</dt><dd>{value:,}</dd></div>' for status, value in counts.most_common())
    return f'''<dl class="state-counts" aria-label="Số gap theo trạng thái">{totals}</dl>
<div class="gap-filters" hidden role="search" aria-label="Lọc ma trận gap">
<label class="filter-field gap-search"><span>Tìm trong ma trận</span><input id="gap-query" type="search" placeholder="Ví dụ OC-001, worktree, permission" autocomplete="off"></label>
{selectors}<button type="button" class="text-button" id="reset-filters">Xóa bộ lọc</button></div>
<div class="gap-toolbar"><p class="gap-count" role="status" aria-live="polite">{len(rows):,} khả năng trong ma trận</p>
<a href="#reports">Đến báo cáo chi tiết</a></div>
<div class="gap-columns" aria-hidden="true"><span>ID / S-ID</span><span>Khả năng</span><span>Trạng thái</span><span>Bằng chứng</span></div>
<ul class="gap-rows" aria-label="Danh sách khả năng">{''.join(entries)}</ul>
<p class="empty" id="gap-empty" hidden>Không tìm thấy khả năng phù hợp. Thử từ khóa khác hoặc xóa bộ lọc.</p>'''


def shell_comparison():
    return '''<div class="shell-grid">
<figure class="shell-figure">
<figcaption><strong>Orca</strong><span>Workspace và nhóm tab</span></figcaption>
<div class="shell-drawing orca-shell">
  <div class="shell-top">Điều hướng cửa sổ <span>Tab nhóm làm việc</span></div>
  <div class="shell-left">App rail tùy chọn<br>Repo<br>Worktree<br>Phiên</div>
  <div class="shell-work">Chat / Terminal<div class="shell-subpane">Editor / Browser</div></div>
  <div class="shell-right">Activity<br>Source control<br>(tùy chọn)</div>
  <div class="shell-footer">Usage và attention</div>
</div>
<p><a href="#orca-shell">Sơ đồ và nguồn Orca</a></p>
</figure>
<figure class="shell-figure">
<figcaption><strong>Termplex</strong><span>Phiên và các chế độ giám sát</span></figcaption>
<div class="shell-drawing term-shell">
  <div class="shell-top">Điều hướng cửa sổ <span>Tab phiên</span></div>
  <div class="shell-left">Split / Database<br>Hosts<br>Workspace<br>Phiên</div>
  <div class="shell-work">Chat / Terminal<div class="shell-subpane">Hoặc Split View / Database</div></div>
  <div class="shell-right">Details<br>Changes<br>Files<br>(trong Chat)</div>
  <div class="shell-footer">Usage và trạng thái phiên</div>
</div>
<p><a href="#termplex-shell">Sơ đồ và nguồn Termplex</a></p>
</figure></div>
<p class="shell-note"><code>INFERRED · STATIC</code> Sơ đồ vùng theo mã tại hai SHA. Ghi chú từng hệ thống đánh dấu các vùng đã đối chiếu với ảnh công bố.</p>'''


def render_nav():
    items = [('verdict', 'Kết luận'), ('shells', 'Hai bố cục'), ('gap-explorer', 'Ma trận gap')]
    captions = {'architecture': 'Kiến trúc', 'comparison': 'Luồng làm việc', 'roadmap': 'Roadmap'}
    items.extend((key, captions[key]) for key, path, _ in REPORT_DOCUMENTS if key in captions and path.is_file())
    items.extend([('reports', 'Báo cáo chi tiết'), ('evidence', 'Bằng chứng')])
    return ''.join(f'<a href="#{key}">{caption}</a>' for key, caption in items)


STYLE = '''
:root {
  color-scheme: light;
  --mist: #e9f0f5;
  --paper: #fff;
  --ink: #12374a;
  --sea: #186b85;
  --caution: #9a4b18;
  --rule: #c8d7e0;
  --subtle: #426374;
  --heading: Bahnschrift, "Segoe UI", sans-serif;
  --mono: Consolas, "Cascadia Mono", monospace;
  font: 16px/1.56 "Segoe UI", system-ui, sans-serif;
  color: var(--ink);
  background: var(--mist);
}
*, *::before, *::after { box-sizing: border-box; }
body { margin: 0; }
[hidden] { display: none !important; }
a { color: #105b76; text-underline-offset: .19em; }
a:hover { color: #073b54; }
:focus-visible { outline: 3px solid #176b9d; outline-offset: 4px; }
summary { cursor: pointer; }
button, input, select { font: inherit; }
code, pre { font-family: var(--mono); font-size: .9em; }
code { overflow-wrap: anywhere; }
h1, h2, h3 { font-family: var(--heading); line-height: 1.18; }
h1, h2, h3, h4, p, dl, figure { margin-top: 0; }
h2 { font-size: clamp(1.5rem, 2.5vw, 2rem); letter-spacing: -.025em; margin-bottom: .65rem; }
.skip-link { position: absolute; inset: .6rem auto auto .6rem; z-index: 2; padding: .55rem .85rem; background: var(--paper); transform: translateY(-160%); }
.skip-link:focus { transform: none; }
.frame { display: grid; grid-template-columns: 13rem minmax(0, 72rem); min-height: 100vh; max-width: 88rem; margin-inline: auto; }
.sidebar { position: sticky; top: 0; max-height: 100vh; align-self: start; padding: 2.5rem 1.25rem; overflow: auto; }
.sidebar-title { font-family: var(--heading); font-size: 1.03rem; font-weight: 650; margin: 0 .55rem .65rem; }
.sidebar nav { display: grid; border-top: 1px solid var(--rule); padding-top: .55rem; }
.sidebar nav a { padding: .45rem .55rem; text-decoration: none; border-radius: .25rem; font-size: .9rem; }
.sidebar nav a:hover { background: #d7e7ef; }
.sidebar nav a:focus-visible { outline-offset: -2px; }
.sidebar button { margin: 1.05rem .55rem 0; }
.text-button { background: var(--paper); color: var(--sea); cursor: pointer; border: 1px solid var(--rule); border-radius: .25rem; padding: .36rem .65rem; font-size: .88rem; }
.text-button:hover { border-color: var(--sea); }
main { background: var(--paper); padding: clamp(1.2rem, 4.5vw, 4rem); min-width: 0; }
main > section { margin-top: clamp(2.25rem, 6vw, 4.1rem); scroll-margin-top: 1.15rem; }
.opening { padding: .15rem 0 1.5rem; border-bottom: 2px solid var(--ink); }
.opening h1 { max-width: 15ch; margin-bottom: .7rem; font-size: clamp(2.65rem, 7vw, 5.4rem); line-height: 1.03; letter-spacing: -.055em; }
.opening .lead { max-width: 66ch; color: var(--subtle); font-size: clamp(1rem, 2vw, 1.15rem); }
.pins { margin: 1.25rem 0 .05rem; display: grid; gap: .15rem; }
.pins > div { display: grid; grid-template-columns: 4.9rem minmax(0, 1fr); align-items: baseline; gap: .6rem; }
.pins dt { font-size: .88rem; font-weight: 650; }
.pins dd { margin: 0; color: var(--subtle); }
.draft, .empty { padding: .85rem 1rem; border-left: 3px solid var(--caution); background: #fff6ee; color: #73360c; overflow-wrap: anywhere; }
.draft { margin-top: 1.2rem; }
.shell-grid { display: grid; gap: 1.15rem; grid-template-columns: repeat(2, minmax(0, 1fr)); }
.shell-figure { margin: .5rem 0 0; }
.shell-figure figcaption { display: flex; gap: .3rem .7rem; align-items: baseline; flex-wrap: wrap; margin-bottom: .4rem; }
.shell-figure figcaption strong { font-family: var(--heading); font-size: 1.3rem; }
.shell-figure figcaption span, .shell-note { color: var(--subtle); }
.shell-figure p { margin: .45rem 0 0; font-size: .88rem; }
.shell-drawing { display: grid; grid-template-columns: .95fr 1.5fr .95fr; grid-template-rows: auto minmax(5.4rem, 1fr) auto; background: #ecf4f8; border: 1px solid #9ebbc9; font-size: clamp(.69rem, 1.06vw, .82rem); line-height: 1.4; }
.shell-drawing > div { padding: .48rem .5rem; overflow-wrap: anywhere; }
.shell-top, .shell-footer { grid-column: 1 / -1; background: #d8e8f0; }
.shell-top { font-weight: 650; display: flex; gap: .35rem; justify-content: space-between; border-bottom: 1px solid #adc4d0; }
.shell-footer { border-top: 1px solid #adc4d0; }
.shell-work { background: #f9fcfd; border-inline: 1px solid #adc4d0; }
.shell-left, .shell-right { color: #264e62; }
.shell-subpane { margin: .42rem 0 .15rem; border-top: 1px dashed #789eae; padding-top: .42rem; }
.term-shell .shell-subpane { border: 1px solid #b1c8d3; border-radius: .2rem; padding: .3rem; }
.shell-note { max-width: 68ch; margin: .7rem 0 0; font-size: .89rem; }
.state-counts { display: flex; flex-wrap: wrap; gap: .35rem 1.3rem; margin-bottom: .9rem; }
.state-counts div { display: flex; gap: .35rem; align-items: baseline; }
.state-counts dd { margin: 0; font-variant-numeric: tabular-nums; font-weight: 650; }
.state-counts dt { font-size: .85rem; color: var(--subtle); }
.gap-filters { display: grid; grid-template-columns: minmax(11rem, 1.8fr) repeat(4, minmax(5.8rem, 1fr)) auto; align-items: end; gap: .55rem; padding: .85rem; background: #edf4f8; border: 1px solid var(--rule); }
.filter-field { min-width: 0; display: grid; gap: .24rem; color: var(--subtle); font-size: .8rem; font-weight: 650; }
.filter-field input, .filter-field select { color: var(--ink); width: 100%; min-width: 0; min-height: 2.125rem; padding: .27rem .44rem; background: white; border: 1px solid #9cb6c4; border-radius: .2rem; }
.gap-toolbar { display: flex; flex-wrap: wrap; justify-content: space-between; gap: .3rem .8rem; margin: .65rem 0 .35rem; font-size: .88rem; }
.gap-count { margin: 0; color: var(--subtle); }
.gap-rows { list-style: none; padding: 0; margin: 0; max-height: 34rem; overflow: auto; border-bottom: 1px solid var(--rule); scrollbar-gutter: stable; }
.gap-row { border-top: 1px solid var(--rule); }
.gap-columns, .gap-summary { display: grid; grid-template-columns: minmax(4.5rem, .82fr) minmax(0, 2.45fr) minmax(0, 1.1fr) minmax(0, .9fr); gap: .55rem; align-items: start; padding: .55rem .75rem; }
.gap-columns { background: #e9f2f6; font-size: .79rem; color: var(--subtle); font-weight: 650; }
.gap-summary { position: relative; list-style: none; padding-left: 1.6rem; font-size: .88rem; overflow-wrap: anywhere; }
.gap-summary::-webkit-details-marker { display: none; }
.gap-summary::before { content: '+'; position: absolute; top: .53rem; left: .62rem; font-weight: 700; color: var(--sea); }
.gap-row details[open] .gap-summary::before { content: '−'; }
.gap-summary:hover, .gap-row details[open] > summary { background: #f1f7fa; }
.gap-summary:focus-visible { outline-offset: -3px; }
.gap-columns { padding-left: 1.6rem; }
.gap-identity, .gap-capability { font-weight: 620; }
.gap-summary small { display: block; color: var(--subtle); font-size: .78rem; font-weight: 400; }
.gap-state, .gap-evidence { font-size: .79rem; }
.gap-state { width: fit-content; background: #e5eff4; border-radius: .19rem; padding: .08rem .3rem; font-weight: 650; }
.gap-state.needs { background: #f9e8de; color: #843f17; }
.gap-state.pending { background: #faefce; color: #725508; }
.gap-evidence { color: var(--subtle); }
.gap-detail { display: grid; grid-template-columns: minmax(6rem, 10rem) minmax(0, 1fr); gap: .32rem 1rem; padding: .9rem 1rem 1rem 1.6rem; margin: 0; border-top: 1px solid #e1edf2; font-size: .88rem; }
.gap-detail > dt { font-weight: 650; }
.gap-detail dd { margin: 0; min-width: 0; }
.gap-detail dd p:last-child, .gap-detail dd ul:last-child { margin-bottom: 0; }
.gap-detail dd dl { margin: .2rem 0; }
.report-sheet { margin: 0; border-top: 1px solid var(--rule); scroll-margin-top: 1rem; }
.report-sheet:last-child { border-bottom: 1px solid var(--rule); }
.report-sheet > summary { padding: .72rem .55rem .72rem .15rem; font-family: var(--heading); font-size: 1.08rem; font-weight: 650; color: var(--ink); }
.report-sheet > summary::marker { color: var(--sea); }
.report-sheet > summary:hover { color: var(--sea); }
.report-sheet[open] > summary { background: #eef5f8; padding-left: .55rem; }
.report-sheet .prose { padding: 1rem .15rem 1.4rem; }
.verdict-overview { margin-bottom: 1.15rem; }
.verdict-overview > h2:first-child { margin-top: 0; }
.prose { overflow-wrap: anywhere; }
.prose > h1 { margin-bottom: 1rem; font-size: 1.6rem; }
.prose > h2 { margin: 1.65rem 0 .55rem; font-size: 1.38rem; }
.prose > h3 { margin: 1.3rem 0 .45rem; }
.prose > :is(p, ul, ol, blockquote) { max-width: 77ch; }
.prose :is(ul, ol) { padding-left: 1.3em; }
.prose li + li { margin-top: .24em; }
.prose blockquote { border-left: 3px solid #91b3c3; margin: .7rem 0; padding: .05rem 0 .05rem 1rem; color: var(--subtle); }
.prose blockquote p:last-child { margin-bottom: 0; }
.prose pre { margin: .7rem 0 1rem; padding: .85rem; overflow: auto; background: #eef4f7; border: 1px solid #d6e4eb; }
.prose pre code { font-size: .94em; }
.prose .table-scroll { max-width: 100%; overflow: auto; margin: .65rem 0 1.15rem; }
.prose table { border-collapse: collapse; width: 100%; font-size: .86rem; line-height: 1.48; }
.prose th, .prose td { text-align: left; vertical-align: top; min-width: 4rem; padding: .46rem .54rem; border: 1px solid #dce8ed; }
.prose th { color: var(--ink); background: #e6f0f4; }
.prose tbody tr:nth-child(even) { background: #f7fafb; }
.prose hr { border: 0; border-top: 1px solid var(--rule); }
.evidence-lead { color: var(--subtle); max-width: 75ch; }
.footer { margin-top: 2.5rem; border-top: 1px solid var(--rule); padding-top: .65rem; }
@media (max-width: 1100px) {
  .gap-filters { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .gap-search { grid-column: span 2; }
}
@media (max-width: 880px) {
  .frame { display: block; }
  .sidebar { position: static; display: flex; flex-wrap: wrap; align-items: baseline; gap: .2rem .6rem; padding: .55rem .9rem; }
  .sidebar-title { margin: 0 .35rem 0 0; }
  .sidebar nav { display: flex; flex-wrap: wrap; border-top: 0; padding-top: 0; }
  .sidebar nav a { padding: .25rem .32rem; }
  .sidebar button { margin: 0; }
  .shell-drawing { font-size: .78rem; }
}
@media (max-width: 565px) {
  main { padding: .9rem; }
  .shell-grid { grid-template-columns: minmax(0, 1fr); }
  .gap-filters { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .gap-columns { display: none; }
  .gap-summary { grid-template-columns: 5.1rem minmax(0, 1fr); gap: .22rem .54rem; }
  .gap-evidence { grid-column: 2; }
  .gap-detail { display: block; }
  .gap-detail > dt { margin-top: .45rem; }
  .gap-rows { max-height: 32rem; }
}
@media print {
  :root { font-size: 10pt; color: black; background: white; }
  .frame { display: block; }
  main { padding: 0; }
  main > section { margin-top: 1.55rem; }
  .sidebar, .skip-link, #gap-explorer, .footer { display: none !important; }
  .opening h1 { font-size: 30pt; }
  .report-sheet::details-content { content-visibility: visible !important; }
  .shell-grid { grid-template-columns: repeat(2, minmax(0,1fr)); }
  .shell-figure, tr { break-inside: avoid; }
  h1, h2, h3, .report-sheet > summary { break-after: avoid; }
  .table-scroll, .prose pre { overflow: visible !important; }
  .prose pre { white-space: pre-wrap; }
  a { color: black; }
}
'''


SCRIPT = '''
(() => {
  const filters = document.querySelector('.gap-filters');
  let clearFilters = () => {};
  if (filters) {
    const query = document.querySelector('#gap-query');
    const [sid, status, group, evidence] = filters.querySelectorAll('select');
    const rows = [...document.querySelectorAll('.gap-row')];
    const count = document.querySelector('.gap-count');
    const empty = document.querySelector('#gap-empty');
    const normalize = value => value.toLocaleLowerCase('vi')
      .normalize('NFD').replace(/\\p{M}/gu, '').replace(/đ/g, 'd');
    const indexed = rows.map(row => ({ row, text: normalize(row.textContent) }));
    function update() {
      const terms = normalize(query.value).trim().split(/\\s+/).filter(Boolean);
      let visible = 0;
      for (const { row, text } of indexed) {
        const matches = (!sid.value || row.dataset.sid.split('|').includes(sid.value))
          && (!status.value || row.dataset.status === status.value)
          && (!group.value || row.dataset.group === group.value)
          && (!evidence.value || row.dataset.evidence.split('|').includes(evidence.value))
          && terms.every(term => text.includes(term));
        row.hidden = !matches;
        visible += Number(matches);
      }
      empty.hidden = visible > 0;
      count.textContent = `${visible.toLocaleString('vi')} / ${rows.length.toLocaleString('vi')} khả năng`;
    }
    clearFilters = () => {
      query.value = '';
      for (const select of [sid, status, group, evidence]) select.value = '';
      update();
    };
    query.addEventListener('input', update);
    for (const select of [sid, status, group, evidence]) select.addEventListener('change', update);
    document.querySelector('#reset-filters').addEventListener('click', () => {
      clearFilters();
      query.focus();
    });
    filters.hidden = false;
  }

  const print = document.querySelector('#print-dossier');
  let collapsed = [];
  print.hidden = false;
  print.addEventListener('click', () => window.print());
  window.addEventListener('beforeprint', () => {
    collapsed = [...document.querySelectorAll('.report-sheet details:not([open]), .report-sheet:not([open])')];
    for (const item of collapsed) item.open = true;
  });
  window.addEventListener('afterprint', () => {
    for (const item of collapsed) item.open = false;
    collapsed = [];
  });

  function reveal(hash) {
    let id;
    try { id = decodeURIComponent(hash.slice(1)); }
    catch { return; }
    const target = document.getElementById(id);
    if (!target) return;
    if (target.closest('.gap-row[hidden]')) clearFilters();
    for (let item = target; item; item = item.parentElement) {
      if (item instanceof HTMLDetailsElement) item.open = true;
    }
    requestAnimationFrame(() => target.scrollIntoView({ block: 'start' }));
  }
  document.addEventListener('click', event => {
    const anchor = event.target.closest('a[href^="#"]');
    if (anchor && anchor.hash === location.hash) reveal(anchor.hash);
  });
  window.addEventListener('hashchange', () => reveal(location.hash));
  if (location.hash) reveal(location.hash);
})();
'''


def document_html(rows, missing):
    if missing:
        unavailable = ', '.join(escape(path.name) for path in missing)
        draft = f'<p class="draft">Bản đang tổng hợp. Tệp chờ bổ sung gồm {unavailable}.</p>'
    else:
        draft = ''
    verdict = render_verdict()
    reports = '\n'.join(render_document(*record) for record in REPORT_DOCUMENTS)
    evidence = '\n'.join(render_document(*record) for record in APPENDICES)
    orca_link = f'https://github.com/stablyai/orca/tree/{ORCA}'
    return f'''<!doctype html>
<html lang="vi">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<title>Orca và Termplex | Hồ sơ kỹ thuật</title>
<style>{STYLE}</style>
</head>
<body>
<a class="skip-link" href="#reading">Đến nội dung</a>
<div class="frame">
<aside class="sidebar"><p class="sidebar-title">Hồ sơ kỹ thuật</p>
<nav aria-label="Mục lục">{render_nav()}</nav>
<button type="button" id="print-dossier" class="text-button" hidden>In báo cáo</button></aside>
<main id="reading" tabindex="-1">
<header class="opening">
<h1>Orca và Termplex</h1>
<p class="lead">Đối chiếu kiến trúc, bố cục và luồng làm việc của hai ứng dụng quản lý phiên agent. Tra từng khả năng, bằng chứng và quyết định cho Termplex.</p>
<dl class="pins"><div><dt>Orca</dt><dd><a href="{orca_link}"><code>{ORCA}</code></a></dd></div>
<div><dt>Termplex</dt><dd><code>{TERMPLEX}</code></dd></div></dl>
</header>
{draft}
<section aria-label="Kết luận kỹ thuật">{verdict}</section>
<section id="shells" aria-labelledby="shells-title"><h2 id="shells-title">Hai bố cục làm việc</h2>{shell_comparison()}</section>
<section id="gap-explorer" aria-labelledby="gap-title"><h2 id="gap-title">Ma trận gap</h2>{render_gap_explorer(rows)}</section>
<section id="reports" aria-labelledby="reports-title" tabindex="-1"><h2 id="reports-title">Báo cáo chi tiết</h2>{reports}</section>
<section id="evidence" aria-labelledby="evidence-title"><h2 id="evidence-title">Bằng chứng và phạm vi</h2>
<p class="evidence-lead">Các nhãn <code>VERIFIED</code>, <code>INFERRED</code>, <code>UNVERIFIED</code> và <code>UNKNOWN</code> ghi mức chứng minh của từng kết luận. Cách xác minh ghi riêng với <code>STATIC</code>, <code>TEST</code> và <code>RUNTIME</code>. Báo cáo và ma trận gap đọc được ngoại tuyến. Liên kết nguồn bên ngoài cần kết nối. Liên kết tới tệp bằng chứng bổ sung cần thư mục dữ liệu đi kèm.</p>
{evidence}</section>
<footer class="footer"><a href="#reading">Về đầu báo cáo</a></footer>
</main></div>
<script>{SCRIPT}</script>
</body></html>'''


class DossierCheck(HTMLParser):
    """Check generated HTML and local fragment targets before publication."""

    def __init__(self):
        super().__init__()
        self.ids = Counter()
        self.fragments = set()
        self.sections = 0

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if value := attrs.get('id'):
            self.ids[value] += 1
        if tag in {'iframe', 'object', 'embed', 'img', 'link'} or attrs.get('src'):
            raise ValueError(f'External load or embedded object: {tag}')
        if any(key.startswith('on') for key in attrs):
            raise ValueError(f'Inline event handler: {tag}')
        if (href := attrs.get('href', '')).startswith('#'):
            self.fragments.add(unquote(href[1:]))
        if tag == 'section':
            self.sections += 1


def validate(html, rows, strict):
    check = DossierCheck()
    check.feed(html)
    check.close()
    duplicates = [key for key, occurrences in check.ids.items() if occurrences > 1]
    if duplicates:
        raise ValueError(f'Duplicate HTML IDs: {duplicates[:12]}')
    if any(row['id'] not in check.ids for row in rows):
        raise ValueError('Missing gap row anchors')
    missing_targets = sorted(check.fragments - check.ids.keys())
    if missing_targets:
        message = 'Unresolved source fragments: ' + ', '.join(missing_targets[:20])
        if strict:
            raise ValueError(message)
        print(message)
    if strict and not all(key in check.ids for key, _, _ in [FINAL, *REPORT_DOCUMENTS, *APPENDICES]):
        raise ValueError('Missing report anchors')
    if node := shutil.which('node'):
        subprocess.run([node, '--check', '-'], input=SCRIPT, encoding='utf-8', check=True)
    elif strict:
        raise RuntimeError('Node is required for the final JavaScript syntax check')
    return len(check.ids), check.sections


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--strict', action='store_true', help='Require every report, appendix, and nonempty gap data')
    args = parser.parse_args()
    gap_path = ROOT / 'data' / 'gap_analysis.json'
    inventory_path = ROOT / 'data' / 'orca_capability_inventory.json'
    required = [*(path for _, path, _ in [FINAL, *REPORT_DOCUMENTS, *APPENDICES]), gap_path, inventory_path]
    missing = [path for path in required if not path.is_file() or not path.stat().st_size]
    rows = gap_rows(gap_path)
    if args.strict and (missing or not rows):
        raise SystemExit(f'Missing required inputs: {[path.name for path in missing]}; gap rows: {len(rows)}')
    if args.strict and {row['id'] for row in rows} != {row['id'] for row in gap_rows(inventory_path)}:
        raise SystemExit('Gap matrix and capability inventory have different OC IDs')
    html = document_html(rows, missing)
    anchors, sections = validate(html, rows, args.strict)
    OUTPUT.write_text(html, encoding='utf-8', newline='\n')
    print(f'{OUTPUT.name}: {OUTPUT.stat().st_size:,} bytes, {len(rows):,} gap rows, {anchors:,} anchors, {sections} sections, {len(missing)} inputs pending')


if __name__ == '__main__':
    main()
