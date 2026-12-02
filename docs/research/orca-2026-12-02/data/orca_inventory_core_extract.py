"""Static Orca inventory. Reads source as text, never imports or executes it."""
from collections import Counter, defaultdict
from pathlib import Path
import argparse
from bisect import bisect_right
from functools import lru_cache
import os
import json
import re


parser = argparse.ArgumentParser()
parser.add_argument('source', type=Path)
parser.add_argument('output', type=Path)
args = parser.parse_args()
source = args.source.resolve()
output = args.output.resolve()
pin = '5c723d9c7a6fa450a5903b1e208f5f2cf89199fe'
termplex_pin = '6343fa613ba896f1443e2416b857a119e5cc92f1'
data = defaultdict(list)
directories = Counter()
source_counts = Counter()


@lru_cache(maxsize=1)
def newlines(content):
    return tuple(match.start() for match in re.finditer('\n', content))


def emit(category, path, content, start, name, detail=None):
    row = {'name': name, 'path': path, 'line': bisect_right(newlines(content), start) + 1}
    if detail is not None:
        row['detail'] = detail
    data[category].append(row)


def scan(category, path, content, pattern, group=1):
    for match in re.finditer(pattern, content, re.M):
        emit(category, path, content, match.start(group), match.group(group))


extensions = {'.ts', '.tsx', '.js', '.mjs', '.cjs', '.rs', '.sql'}
source_roots = {'src', 'cloud', 'native', 'tests', 'scripts', '.github'}


def source_entries():
    for directory, dirs, files in os.walk(source, followlinks=False):
        parent = Path(directory)
        dirs[:] = sorted(
            name for name in dirs
            if name not in {'.git', 'node_modules', 'mobile'}
            and (parent / name).relative_to(source).as_posix() != 'docs/site/public'
        )
        for file_name in sorted(files):
            entry = parent / file_name
            if not entry.is_symlink():
                yield entry


for entry in source_entries():
    path = entry.relative_to(source).as_posix()
    parts = path.split('/')
    if parts[0] == 'mobile' or path.startswith('docs/site/public/'):
        continue
    for index in range(1, min(3, len(parts))):
        directories['/'.join(parts[:index])] += 1
    if entry.suffix not in extensions or parts[0] not in source_roots:
        continue
    source_counts['/'.join(parts[:2])] += 1
    content = entry.read_text(encoding='utf-8', errors='replace')
    if entry.suffix == '.rs':
        scan('rust_test_cases', path, content, r'#\[(?:\w+::)?test(?:\([^\n]*\))?\]\s*(?:#\[[^\n]*\]\s*)*(?:async )?fn\s+([A-Za-z_][\w]*)')
    if re.search(r'\.(?:test|spec|fixture)(?:-fixture)?\.[^.]+$', path) or re.search(
        r'/(?:__tests__|__mocks__|__fixtures__|testing|tests)/', path
    ) or parts[0] == 'tests':
        scan('test_cases', path, content, r'\b(?:it|test|describe)(?:\.(?:skip|only|todo|concurrent))?\(\s*[\'"`]([^\'"`\n]+)')
        continue

    scan('electron_ipc', path, content, r'\b(?:ipcMain|ipc)\.(?:handle|handleOnce|on|once)\(\s*[\'"`]([^\'"`\n]+)')
    scan('electron_ipc_indirect', path, content, r'\b(?:ipcMain|ipc)\.(?:handle|handleOnce|on|once)\(\s*([A-Za-z_$][\w.$]*)')
    scan('electron_preload', path, content, r'\bipcRenderer\.(?:invoke|send|sendSync|on|once|postMessage)\(\s*[\'"`]([^\'"`\n]+)')
    scan('electron_events', path, content, r'\b(?:webContents|sender)\.(?:send|postMessage)\(\s*[\'"`]([^\'"`\n]+)')
    scan('runtime_rpc', path, content, r'\bdefine(?:Streaming)?Method\(\{\s*(?:\w+\s*:\s*[\w.]+,\s*)*name:\s*[\'"`]([^\'"`\n]+)')
    scan('runtime_rpc_indirect', path, content, r'\bdefine(?:Streaming)?Method\(\{\s*(?:\w+\s*:\s*[\w.]+,\s*)*name:\s*([A-Za-z_$][\w.$]*)')
    scan('database_tables', path, content, r'\bCREATE (?:VIRTUAL )?TABLE(?: IF NOT EXISTS)? ([\w${}.]+)')
    if path.startswith('src/cli/specs/'):
        for match in re.finditer(r'^\s*path:\s*\[((?:\s*[\'"][^\'"\n]+[\'"],?)+\s*)\]', content, re.M):
            name = ' '.join(re.findall(r'[\'"]([^\'"]+)[\'"]', match[1]))
            emit('cli_commands', path, content, match.start(1), name)
        scan('cli_flags', path, content, r'[\'"`]((?<![\w-])--[a-z][a-z0-9-]*)[\'"`]')
        for flags in re.finditer(r'\ballowedFlags:\s*\[([^\]]*)\]', content):
            for flag in re.finditer(r"""['"]([a-z][a-z0-9-]*)['"]|\.\.\.([A-Z][A-Z0-9_]*)""", flags[1]):
                if flag[1]:
                    emit('cli_allowed_flags', path, content, flags.start(1) + flag.start(1), '--' + flag[1])
                else:
                    emit('cli_allowed_flag_groups', path, content, flags.start(1) + flag.start(2), flag[2])
    if path == 'src/shared/cli/cli-argument-boundary.ts':
        scan('cli_global_flag_tokens', path, content, r"""['"]([a-z][a-z0-9-]*)['"]""")
        scan('cli_flags', path, content, r'[\'"`](--[a-z][a-z0-9-]*)[\'"`]')
    if path in {'src/shared/settings/global-settings-base.ts', 'src/shared/settings/global-settings-types.ts'}:
        scan('settings_fields', path, content, r'^  ([A-Za-z_$][\w$]*)\??:\s*[^\n]+')
    if path == 'src/shared/settings/default-global-settings.ts':
        scan('settings_defaults', path, content, r'^    ([A-Za-z_$][\w$]*):\s*[^\n]+')
    if path.startswith('src/shared/settings/') and re.search('experimental|feature.flag', path):
        scan('experimental_settings_fields', path, content, r'^  ([A-Za-z_$][\w$]*)\??:\s*[^\n]+')
    scan('feature_gate_calls', path, content, r'\b(?:isFeatureEnabled|getFeatureFlag|useFeatureFlag|isFeatureFlagEnabled)\(\s*[\'"`]([^\'"`\n]+)')
    if path.startswith(('src/main/', 'src/preload/', 'src/shared/', 'src/renderer/')):
        scan('experimental_references', path, content, r'\b(experimental[A-Z][\w]*)\b')
        scan('environment_references', path, content, r'\bprocess\.env\.(ORCA_[A-Z0-9_]+)\b')
    if path.startswith('src/main/runtime/agent-session/installation/'):
        scan('structured_provider_references', path, content, r"""\bagent:\s*['"]([\w-]+)['"]""")
    if path.startswith('src/shared/agent-session/') and 'catalog' in path:
        scan('structured_catalog_candidates', path, content, r"""\b(?:agent|id|provider):\s*['"]([\w-]+)['"]""")
    if path.startswith('src/renderer/src/lib/agent-catalog/agent-catalog-entries-'):
        scan('agent_picker_ids', path, content, r'^\s*id: [\'"`]([^\'"`\n]+)')
    if path in {'src/shared/agent-launch/catalog/tui-agent.ts', 'src/shared/agent-launch/catalog/tui-agent-config.ts'}:
        scan('tui_agent_definitions', path, content, r'^  [\'"`]?([\w-]+)[\'"`]?\s*:\s*\{')
    if path == 'src/shared/telemetry/telemetry-event-registry.ts':
        scan('telemetry_registry', path, content, r'^  [\'"`]?([\w.-]+)[\'"`]?\s*:\s*\w+Schema\b')
    scan('telemetry_capture', path, content, r'\b(?:capture|track|captureEvent|trackEvent)\(\s*[\'"`]([^\'"`\n]+)')
    if path.startswith(('src/main/persistence/', 'src/main/native-chat/', 'src/main/daemon/', 'src/main/agent-hooks/', 'src/main/runtime/')):
        scan('persisted_file_candidates', path, content, r'''["']([\w.@/-]+\.(?:sqlite3?|db|jsonl|json))["']''')
    if path.startswith(('src/main/notifications/', 'src/shared/notifications/', 'src/shared/agent-status/', 'src/shared/native-chat/')):
        scan('notification_or_event_types', path, content, r'''\b(?:type|kind|event):\s*["']([\w.:-]+)["']''')


for category, rows in sorted(data.items()):
    (output / f'orca_inventory_core_{category}.json').write_text(
        json.dumps({'ORCA_SHA': pin, 'TERMPLEX_SHA': termplex_pin, 'items': rows}, ensure_ascii=False, indent=2) + '\n',
        encoding='utf-8',
    )

summary = {
    'ORCA_SHA': pin,
    'TERMPLEX_SHA': termplex_pin,
    'source_roots': sorted(source_roots),
    'source_extensions': sorted(extensions),
    'skips': ['.git', 'node_modules', 'mobile', 'docs/site/public', 'symlinks'],
    'method': 'Regex captures at literal or identifier line. Test paths scanned separately. Candidates may contain duplicates, examples, comments or unresolved expressions.',
    'source_files': dict(sorted(source_counts.items())),
    'directories': dict(sorted(directories.items())),
    'categories': {
        category: {'occurrences': len(rows), 'distinct_names': len({row['name'] for row in rows})}
        for category, rows in sorted(data.items())
    },
}
(output / 'orca_inventory_core_extraction_summary.json').write_text(
    json.dumps(summary, ensure_ascii=False, indent=2) + '\n', encoding='utf-8'
)
print(json.dumps(summary['categories'], indent=2))
