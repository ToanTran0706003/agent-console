"""Validate pinned source citations and select reproducible manual review samples."""
from pathlib import Path
from urllib.parse import unquote
import json, math, random, re, subprocess, os

ROOT = Path(__file__).resolve().parents[1]
PINS = {'orca': '5c723d9c7a6fa450a5903b1e208f5f2cf89199fe', 'termplex': '6343fa613ba896f1443e2416b857a119e5cc92f1'}
REPOS = {'orca': Path(os.environ['ORCA_REPO']), 'termplex': Path(os.environ['TERMPLEX_REPO'])}
LANES = {
 'A': ['reports/03_orca_releases.md','reports/06_orca_history.md'],
 'B': ['reports/02_orca_external.md'],
 'C': ['reports/04_orca_architecture.md'],
 'D': ['notes/orca_security.md','notes/quality_comparison.md'],
 'E': ['reports/01_termplex_baseline.md','reports/07_termplex_audit.md'],
 'F': ['reports/05_orca_ui_layout.md','notes/termplex_ui.md'],
 'MAIN': ['reports/08_gap_list.md','reports/09_comparison.md','reports/10_security_reliability_perf.md','reports/11_strategy_roadmap.md','reports/FINAL_REPORT.md'],
}
ORCA = re.compile(r'https://github\.com/stablyai/orca/blob/([a-f0-9]{40})/([^\s)#]+)#L(\d+)(?:-L(\d+))?')
PINNED_URL = re.compile(r'https://github\.com/(stablyai/orca|ToanTran0706003/agent-console)/blob/([a-f0-9]{40})/([^\s)#?]+)(?:#L(\d+)(?:-L(\d+))?)?')
LOCAL = re.compile(r'(?<![\w/-])((?:crates|src-tauri|ui|\.github|docs|fixtures|scripts|tools)/[\w./@+-]+\.(?:rs|tsx?|json|toml|ya?ml|md|mjs|sql|txt|bin|ps1|css)):(\d+)(?:[-–](\d+))?')

def source_objects(repo, keys):
 keys = sorted(set(keys))
 if not keys: return {}
 proc = subprocess.run(['git','-C',str(repo),'cat-file','--batch'], input=('\n'.join(keys)+'\n').encode(), capture_output=True, check=True)
 data, offset, objects = proc.stdout, 0, {}
 for key in keys:
  end = data.index(b'\n', offset)
  header = data[offset:end].decode()
  offset = end+1
  if header.endswith(' missing'):
   objects[key] = None
   continue
  _, kind, size = header.split()
  raw = data[offset:offset+int(size)]
  offset += int(size)+1
  objects[key] = raw.decode('utf-8',errors='replace').splitlines() if kind=='blob' else None
 return objects

def main():
 citations = []
 missing_reports = []
 for lane, paths in LANES.items():
  for path in paths:
   file = ROOT/path
   if not file.exists():
    missing_reports.append(path)
    continue
   text = file.read_text(encoding='utf-8-sig')
   for m in PINNED_URL.finditer(text):
    citations.append(dict(lane=lane,report=path,repo='orca' if m[1]=='stablyai/orca' else 'termplex',sha=m[2],path=unquote(m[3]),start=int(m[4] or 1),end=int(m[5] or m[4] or 1),text=m[0],anchor_present=bool(m[4])))
   # Local refs in Orca URLs must not be misclassified.
   clean = PINNED_URL.sub('',text)
   for m in LOCAL.finditer(clean):
    citations.append(dict(lane=lane,report=path,repo='termplex',sha=PINS['termplex'],path=m[1],start=int(m[2]),end=int(m[3] or m[2]),text=m[0]))
 caches = {repo: source_objects(REPOS[repo], [c['sha']+':'+c['path'] for c in citations if c['repo']==repo]) for repo in REPOS}
 failures = []
 for c in citations:
  lines = caches[c['repo']].get(c['sha']+':'+c['path'])
  c['exists'] = lines is not None
  c['line_bounds_valid'] = lines is not None and 1<=c['start']<=c['end']<=len(lines)
  if not c['line_bounds_valid']: failures.append(c)
 samples = []
 for lane in LANES:
  if lane=='MAIN': continue
  unique = { (c['repo'],c['sha'],c['path'],c['start'],c['end']):c for c in citations if c['lane']==lane and c['line_bounds_valid'] and c.get('anchor_present',True) }
  values = sorted(unique.values(),key=lambda c:(c['repo'],c['path'],c['start'],c['end']))
  n = min(len(values), max(5,math.ceil(.2*len(values))))
  for c in random.Random('orca-termplex-'+lane).sample(values,n):
   lines = caches[c['repo']][c['sha']+':'+c['path']]
   # Sample quote includes anchor and bounded nearby context; reviewer can expand specific spans.
   excerpt = '\n'.join(f'{i+1}: {lines[i]}' for i in range(max(0,c['start']-2),min(len(lines),max(c['start']+2,min(c['end'],c['start']+7)))))
   samples.append({**c,'excerpt':excerpt,'manual_verdict':'PENDING'})
 result = {'pins':PINS,'method':'git cat-file --batch at cited SHA; path existence and line bounds, not semantic truth. Reproducible random 20% min5 per lane; manual semantic review tracked separately. Regex detects explicit URL/path:line refs, not abbreviated relative :line refs.', 'citation_count':len(citations),'unique_path_count':len(set((c['repo'],c['sha'],c['path']) for c in citations)),'missing_reports':missing_reports,'failures':failures,'lane_counts':{lane:{'citations':sum(c['lane']==lane for c in citations),'sample':sum(c['lane']==lane for c in samples)} for lane in LANES},'citations':citations}
 (ROOT/'data/citation_validation.json').write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding='utf-8')
 (ROOT/'data/citation_manual_samples.json').write_text(json.dumps(samples,ensure_ascii=False,indent=2),encoding='utf-8')
 out=['# Reproducible source citation sample','Both pins: '+json.dumps(PINS),'Manual verdicts PENDING until leader reads excerpts.']
 for i,c in enumerate(samples,1): out.extend([f'\n## {i}. Lane {c["lane"]} · {c["path"]}:{c["start"]}-{c["end"]}',f'Report: {c["report"]}',f'```\n{c["excerpt"]}\n```'])
 (ROOT/'notes/citation_samples.md').write_text('\n'.join(out),encoding='utf-8')
 print(json.dumps({k:result[k] for k in ['citation_count','unique_path_count','missing_reports','failures','lane_counts']},ensure_ascii=False,indent=2))

if __name__=='__main__': main()
