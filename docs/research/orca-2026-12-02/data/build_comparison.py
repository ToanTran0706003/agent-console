"""Merge evidence feeds; explicit reviewed rules are a crosswalk, not a feature detector."""
from pathlib import Path
from collections import Counter
import json, re

ROOT=Path(__file__).resolve().parents[1]
O='5c723d9c7a6fa450a5903b1e208f5f2cf89199fe'
T='6343fa613ba896f1443e2416b857a119e5cc92f1'
FEEDS=['orca_external_capabilities.json','orca_inventory_core_capabilities.json','orca_inventory_ui_capabilities.json','orca_inventory_quality_capabilities.json','orca_inventory_quality_reconcile_candidate.json','orca_history_candidates.json']
OVERRIDES=['comparison_quality_overrides.json','termplex_comparison_overrides.json','comparison_ui_overrides.json','comparison_main_overrides.json']
TREF={
 'S01':('src-tauri/src/main.rs',74,'main / Core::open_inner'),
 'S02':('crates/ac-core/src/projects.rs',178,'ProjectService'),
 'S03':('crates/ac-core/src/sessions/mod.rs',487,'SessionService::create_inner / delete_inner'),
 'S04':('crates/ac-core/src/model.rs',401,'AgentKind; agents/mod.rs factory'),
 'S05':('crates/ac-core/src/sessions/runtime_chat/mod.rs',1582,'ChatRuntime::start_locked_with'),
 'S06':('crates/ac-core/src/pty.rs',605,'PtyManager'),
 'S07':('ui/src/features/chat/ChatView.tsx',32,'ChatView'),
 'S08':('crates/ac-core/src/sessions/runtime_chat/asks.rs',23,'answer_permission / PendingAsk'),
 'S09':('crates/ac-core/src/sessions/mod.rs',942,'recover_after_restart'),
 'S10':('src-tauri/src/commands/git.rs',13,'git_status / git_diff / git_commit'),
 'S11':('ui/src/features/changes/ChangesView.tsx',86,'FileList / ChangesView'),
 'S12':('ui/src/features/needs/NeedsQueue.tsx',29,'NeedsQueue'),
 'S13':('crates/ac-core/src/team/mcp.rs',28,'handle'),
 'S14':('crates/ac-core/src/accounts.rs',65,'AccountService'),
 'S15':('ui/src/app/App.tsx',202,'AppBody'),
 'S16':('crates/ac-core/src/ledger/service.rs',33,'LedgerService'),
 'S17':('crates/ac-core/src/team/mcp.rs',28,'handle; Cargo manifest binaries'),
 'S18':('crates/ac-core/src/hosts/exec.rs',37,'host_argv'),
 'S19':('crates/ac-core/src/files.rs',29,'resolve; team/http.rs admission'),
 'S20':('.github/workflows/ci.yml',17,'check'),
 'S21':('crates/ac-core/src/pty.rs',438,'bounded replay / pacing'),
 'S22':('src-tauri/tauri.conf.json',27,'bundle / NSIS currentUser'),
 'S23':('crates/ac-core/src/diagnostics.rs',11,'export'),
 'S24':('crates/ac-core/src/agent_switch/schedule.rs',1,'scheduled send; no bot registry'),
 'S25':('ui/src/features/settings/panes/projects/ticket.tsx',7,'TICKET_PRESETS; no hosted connector'),
 'S26':('src-tauri/src/main.rs',27,'compiled Tauri plugins; no user extension host'),
 'S27':('README.md',124,'Documentation'),
}
GROUP={'S01':'Cơ chế kỹ thuật','S02':'Tính năng','S03':'Độ tin cậy','S04':'Tính năng','S05':'Độ tin cậy','S06':'Cơ chế kỹ thuật','S07':'Tính năng','S08':'Bảo mật','S09':'Độ tin cậy','S10':'Workflow','S11':'Workflow','S12':'Tính năng','S13':'Workflow','S14':'Tính năng','S15':'Bố cục & UI','S16':'Workflow','S17':'Cơ chế kỹ thuật','S18':'Cơ chế kỹ thuật','S19':'Bảo mật','S20':'Test & CI','S21':'Cơ chế kỹ thuật','S22':'Packaging & update','S23':'Độ tin cậy','S24':'Tính năng','S25':'Tính năng','S26':'Tính năng','S27':'Tài liệu'}

def tlink(sid):
 p,l,s=TREF[sid]
 return f'`{p}:{l}` — `{s}`; TERMPLEX_SHA `{T}`'

def assessment(c):
 """Use static evidence reviewed in 01/04/05/07 and negative_findings.json.

 Conservative UNKNOWN is intentional for unmatched granular mechanisms.
 """
 n=c['name'].casefold(); sid=c['sid']
 # status, exact difference, negative query, decision, rationale
 v=('UNKNOWN','Cần đối chiếu cơ chế cụ thể; không suy từ cùng tên subsystem.',None,'INVESTIGATE','Chưa đủ bằng chứng để ưu tiên thay đổi.')
 if sid=='S01':
  if any(x in n for x in ['daemon backend','độc lập với ui','execution host','durable process']):
   v=('MỘT PHẦN','Có job-owned child và remote tmux; chưa có daemon local duy trì PTY qua restart UI.','remote_runtime','INVESTIGATE','Chốt contract resume trước khi thêm process supervisor riêng.')
  elif 'rpc' in n:
   v=('MỘT PHẦN','Có Team MCP loopback scope hẹp; chưa có runtime API điều khiển toàn desktop/CLI.','external_cli','DEFER','Bề mặt RPC rộng tăng auth và compatibility burden.')
  else: v=('KHÁC CÁCH','React → Api → Tauri commands → Rust Core; ErrorBoundary và event bridge thay Electron/preload.',None,'ADAPT','Giữ Tauri/Core, chỉ học boundary và recovery contract.')
 elif sid=='S02':
  if 'ngoài orca' in n:
   v=('MỘT PHẦN','Tạo/reuse Git branch và đăng ký project có thật; chưa chứng minh catalog mọi worktree ngoài app.',None,'INVESTIGATE','Thử adopt/reconcile external worktree trước khi xây UI mới.')
  else: v=('CÓ','Project scan/add/init/clone, folder project, host mapping và project groups có source thật.',None,'ADOPT','Giữ implementation hiện tại; test identity và multi-host là acceptance chính.')
 elif sid=='S03':
  if 'conductor' in n:
   v=('THIẾU','Không có bộ nhập Conductor setup; Orca account import của Termplex là chức năng khác.','import','DEFER','Chỉ làm khi có người dùng thực sự di chuyển từ Conductor.')
  elif any(x in n for x in ['nested','marker','reappearing','gián đoạn','metadata khỏi','registration còn']):
   v=('MỘT PHẦN','Có lock toàn service, Git/junction/dirty guards; chưa tương đương nested preview, marker fencing và reconcile Git/DB sau gián đoạn.',None,'ADAPT','Ưu tiên data safety và fault-injection; không sao chép toàn workspace stack.')
  elif any(x in n for x in ['path claim','preparation có lock','đụng exact','candidate hậu tố']):
   v=('KHÁC CÁCH','Mutex worktrees + tên/branch candidate + Git arbitrate; Orca thêm host-scoped claims và Git preparation locks.',None,'ADAPT','Chỉ tách lock khi test chứng minh contention hoặc race với bên ngoài.')
  elif 'ignored' in n:
   v=('MỘT PHẦN','Cleanup Termplex phân biệt regenerable/ignored data, giữ unknown và bảo vệ junction; khác phạm vi preview dữ liệu mất khi explicit delete.',None,'ADAPT','Bổ sung fixture explicit delete, ignored secrets và replacement checkout.')
  else: v=('CÓ','Tạo worktree/base ref/setup, dirty refusal và delete qua Git đã có; edge cases riêng xem các hàng reliability.',None,'ADOPT','Giữ flow hiện tại và bổ sung fault matrix ở ranh giới Git/DB.')
 elif sid=='S04':
  if any(x in n for x in ['catalog','provider','custom','agent config']):
   v=('MỘT PHẦN','Factory hiện hỗ trợ Claude/Codex/Blank; chưa có catalog provider rộng hoặc custom adapter tương đương Orca.','provider_breadth','DEFER','Thêm provider theo nhu cầu, không mở extension API chỉ vì đối thủ có.')
  else: v=('KHÁC CÁCH','Termplex health/CLI override và adapter argv có thật; scanner/capability discovery khác nền tảng.',None,'ADAPT','Giữ typed adapters, kiểm CLI/version drift và Windows quoting.')
 elif sid=='S05':
  if 'hibernat' in n:
   v=('KHÁC CÁCH','Có idle_sleep_minutes, recheck pending asks, stop child và wake bằng saved agent_ref; chưa theo visibility pane/host như Orca.',None,'ADAPT','Cải thiện policy trên idle-sleep hiện tại; không thêm subsystem hibernation trùng.')
  elif any(x in n for x in ['windows','owner','process identity']):
   v=('MỘT PHẦN','Có Job Object/PID, generation và process-kill guards; mức tương đương hook birth-time evidence cần fixture native cụ thể.',None,'INVESTIGATE','Kiểm PID reuse và grandchild trên Windows trước khi khẳng định parity.')
  else: v=('CÓ','RuntimeRouter, adapter spawn/send/interrupt/restart và provider resume refs có thật; xem S06/S09 cho process durability.',None,'ADAPT','Giữ lifecycle hiện tại, thêm crash/restart matrix và stale-generation assertions.')
 elif sid=='S06':
  if 'rust' in n:
   v=('KHÁC CÁCH','Termplex đã dùng Rust Core + portable-pty; Orca Rust host là daemon độc lập có Node fallback.',None,'INVESTIGATE','Cùng ngôn ngữ không chứng minh cùng durability; tránh rewrite terminal.')
  else: v=('KHÁC CÁCH','portable-pty/xterm và subscription replay/ack/resize thay daemon/router/ConPTY startup path của Orca.',None,'ADAPT','Đo native startup, throughput, descendants và detach trước khi thay kiến trúc.')
 elif sid=='S07':
  if any(x in n for x in ['route switching','cùng session','chuyển chat','chat và terminal']):
   v=('MỘT PHẦN','Có Chat và Terminal khi tạo phiên; chưa có đổi mode cùng phiên giữ execution context.','embedded_browser','INVESTIGATE','Contract provider/process/context phải rõ trước nút đổi mode.')
  else: v=('CÓ','Chat transcript/Markdown/tools/input queue và Terminal mode có implementation; không đồng nghĩa rendering parity.',None,'ADAPT','Giữ normalized events và pagination; tập trung UX/tool fidelity có test.')
 elif sid=='S08':
  if 'repository hook' in n:
   v=('MỘT PHẦN','Setup script có ask policy và trusted config; chưa tương đương every hook-command approval registry.',None,'ADAPT','Test repo-supplied setup và explicit user consent trước command execution.')
  elif 'terminal-only' in n:
   v=('MỘT PHẦN','Native chat permission tốt hơn raw inference; terminal hook approval bị giới hạn Claude team; không coi mọi terminal là control protocol.',None,'ADAPT','Hiện đúng capability theo runtime và kiểm stale/timeout/deny recovery.')
  else: v=('CÓ','Typed asks, single removal, deadline, masked secret answers và transcript resolution đã có.',None,'ADAPT','Bổ sung cancellation/restart race tests; không xây policy engine tổng quát lúc này.')
 elif sid=='S09':
  if any(x in n for x in ['terminal checkpoint','durable','read-only','host']):
   v=('MỘT PHẦN','SQLite session/transcript và remote tmux recovery đã có; chưa tương đương durable terminal checkpoint hoặc journal read-only fallback.',None,'ADAPT','Xác minh restart/corrupt-data behavior rồi thêm recovery vừa đủ.')
  else: v=('CÓ','Session DB, transcript pagination/search và history/resume có thật; UI/provider ref và process handle tách nhau.',None,'ADAPT','Giữ SQLite, thêm integrity/fault injection và recovery messages.')
 elif sid=='S10':
  if any(x in n for x in ['github','pull request','pr review','actions','check','gitlab']):
   v=('THIẾU','Có status/stage/discard/commit/AI message; chưa có hosted PR review/CI round trip.','github_delivery','ADAPT','Ưu tiên mở PR/CI read-only có scope nhỏ sau review loop local.')
  else: v=('MỘT PHẦN','Git local có status/diff/commit; độ phủ mỗi command từ Orca phải đối chiếu IPC và error recovery.',None,'ADAPT','Hoàn thiện workflow cần dùng, không dựng git client đầy đủ.')
 elif sid=='S11':
  if any(x in n for x in ['comment','note','inline','anchor','feedback']):
   v=('THIẾU','Diff viewer/file-level stage đã có; chưa có annotation có anchor và feedback gửi agent.','inline_review','ADAPT','Đây là khoảng trống core review-loop có giá trị; cần stable anchor + stale handling + tests.')
  else: v=('MỘT PHẦN','Có unified diff và viewer theo file; chưa tương đương multi-file review/editor model của Orca.',None,'ADAPT','Bắt đầu từ read/review, giữ external editor cho tác vụ chỉnh sửa đầy đủ.')
 elif sid=='S12':
  if any(x in n for x in ['activity page','feed']):
   v=('MỘT PHẦN','NeedsQueue, sidebar predicates và desktop notifications có thật; chưa có activity feed độc lập đa nguồn.',None,'DEFER','Ưu tiên low-noise và canonical needs count trước timeline tổng hợp.')
  else: v=('CÓ','Needs/error/working predicates, queue, badge và desktop notification rules đã có.',None,'ADAPT','Kiểm notification dedupe/focus/quiet policy trên real desktop.')
 elif sid=='S13':
  v=('MỘT PHẦN','Có lead/workers, session scopes, spawn approval, budgets, stop/retry và meeting; chưa tương đương durable task DAG/mailbox/runtime orchestration.',None,'ADAPT','Củng cố team controller hiện tại; chỉ bổ sung dependency/cancel contracts có nhu cầu.')
 elif sid=='S14':
  v=('MỘT PHẦN','Accounts/config_dir, login/status, account switch, usage/limits/analytics đã có cho Claude/Codex; không bao phủ catalog rộng và mọi refresh surface Orca.',None,'ADAPT','Giữ account identity safety, hiển thị độ mới/scope quota và failures.')
 elif sid=='S15':
  if any(x in n for x in ['dictation','voice','computer use']):
   v=('THIẾU','Không có dictation/voice/computer-control settings tương đương.','speech','DEFER','Không thuộc điều kiện hoàn tất core coding workflow.')
  elif any(x in n for x in ['floating','nổi','kanban','space manager','activity strip','app rail tùy','rail điều hướng','browser']):
   v=('THIẾU','Shell hiện có sidebar/titlebar/details/grid; chưa có destination rail, Kanban/Space/floating-workspace/browser surface tương ứng.','layout','DEFER','Giữ shell đơn giản; chỉ thêm khi user journey chứng minh lợi ích.')
  elif any(x in n for x in ['split tree','tab hỗn hợp','workbench và panel','panel phải sắp']):
   v=('MỘT PHẦN','Có tabs, Details pane và SplitView session peeks; chưa có mixed-content tab groups/split tree nhiều pane độc lập.','layout','ADAPT','Thử mixed terminal+diff split nhỏ; giữ peeks grid cho monitoring.')
  elif 'menu native' in n:
   v=('KHÁC CÁCH','AppMenu/Tray và registry appActions có thật; chưa có desktop updater command cùng menu.',None,'ADAPT','Giữ command registry thống nhất; updater phụ thuộc packaging contract.')
  elif any(x in n for x in ['baseline và generation','phím theo ngữ cảnh','shortcut theo hệ']):
   v=('MỘT PHẦN','Có tabs restore guard, per-context chords, configurable shortcuts; profile/platform/generation semantics không mặc nhiên tương đương.',None,'ADAPT','Test async restore/save và terminal key ownership trên platform đích.')
  else: v=('CÓ','Termplex đã có shell/titlebar/details resize, palette/files shortcuts, setup guide, settings search, StatusBar và ErrorBoundary.',None,'ADAPT','Học interaction có ích, không sao chép branding hoặc shell nhiều tầng.')
 elif sid=='S16':
  if any(x in n for x in ['bot','soul','memory.md']):
   v=('KHÁC CÁCH','Ledger ticket + provider handoff/conversations đáp ứng context coding; chưa có bot identity/memory lifecycle.','memory','DEFER','Giữ decision memory gần ticket; không đổi thành bot platform.')
  elif any(x in n for x in ['skills page','artifacts','share link']):
   v=('THIẾU','Chưa có kho Skills/Artifacts chia sẻ trong desktop như Orca.','plugins','DEFER','Đặt sau stable coding/review loop và nhu cầu chia sẻ thật.')
  else: v=('KHÁC CÁCH','LedgerService và agent-switch brief/parked conversation khác bot memory/history.',None,'ADAPT','Làm rõ tried/rejected facts và handoff provenance trên cấu trúc hiện có.')
 elif sid=='S17':
  v=('THIẾU','Team MCP là API nội bộ scope hẹp; chưa có public desktop CLI browser/terminal/workspace/computer-control tương đương.','external_cli','DEFER','Mở API tăng compatibility/auth surface; không cần để đạt core developer UX.')
 elif sid=='S18':
  if any(x in n for x in ['pair','runtime','scheduler','managed','cloud','vm']):
   v=('MỘT PHẦN','SSH/WSL/Docker, tmux/reconnect, files/git/ports và host ops đã có; chưa có paired runtime để desktop khác điều khiển app và native remote chat.','remote_runtime','DEFER','Phân biệt remote agent host với remote desktop runtime; chưa cần control plane mới.')
  else: v=('KHÁC CÁCH','Host_argv + system SSH/WSL/Docker + tmux thay SSH2/session server; standalone host terminal và port forwarding đã có.',None,'ADAPT','Kiểm host identity/reconnect/quoting và giữ existing transport.')
 elif sid=='S19':
  if any(x in n for x in ['device','pairing','remote runtime websocket']):
   v=('KHÔNG ÁP DỤNG','Termplex chưa có paired desktop runtime này; không có endpoint tương đương để áp credential protocol.',None,'DEFER','Yêu cầu threat model nếu sau này mở paired runtime.')
  elif any(x in n for x in ['webview khách','navigation','ipc sender','sandbox renderer']):
   v=('KHÁC CÁCH','Tauri capabilities, typed commands và Markdown không raw HTML là boundary khác; csp:null cần hardening test, không chứng minh exploit.',None,'ADAPT','CSP/capability review với packaged app; không thêm Electron-style preload.')
  elif any(x in n for x in ['marker','home authority','xóa worktree']):
   v=('MỘT PHẦN','Có canonical Git ownership, dirty checks và unlink junction; chưa chứng minh marker-fenced replacement checkout coverage.',None,'ADAPT','Ưu tiên replacement/junction/locked-handle safety fixtures.')
  elif any(x in n for x in ['owner token','admission']):
   v=('KHÁC CÁCH','Team loopback có per-session token, Host/Origin/body/deadline guards; không phải full runtime owner token.',None,'ADAPT','Giữ least-scope token; test replay/revoke/session mix.')
  else: v=('MỘT PHẦN','Termplex có boundary tương ứng một phần; không gán parity cho SSH trust/OS secret store/approval chỉ từ framework.',None,'INVESTIGATE','Đối chiếu native Windows fixtures và trust boundary trước mở rộng.')
 elif sid=='S20':
  if any(x in n for x in ['packaged','golden','electron','wsl','grandchild','handover','security','đa hệ','multi','shard','change','performance contracts']):
   v=('MỘT PHẦN','Có Windows CI, Rust integration/fixtures/FakeApi/Vitest và perf budgets; chưa chứng minh cùng packaged/native/OS matrix và change-aware fanout.',None,'ADAPT','Ưu tiên installed Windows golden journeys và real descendant tests; không sao chép CI complexity.')
  else: v=('CÓ','Có CI và source-backed tests; static suite presence khác fresh runtime results, xem report07.',None,'ADAPT','Test critical invariants hơn tối đa số lượng test.')
 elif sid=='S21':
  if any(x in n for x in ['virtualize','combined diff','benchmark','watcher','startup windows','churn','perf']):
   v=('MỘT PHẦN','Có transcript pagination, bounded PTY replay và budget tests; viewport virtualization/isolation/CDP benchmark tương đương chưa được chứng minh.',None,'INVESTIGATE','Đo cùng fixture trước tối ưu hoặc tách process.')
  else: v=('KHÁC CÁCH','Termplex dùng pacing/ack/replay và coalescing; Orca hysteresis producer pause/resume per-PTY.',None,'ADAPT','Kiểm fairness, hidden panes, stale ACK và tail recovery.')
 elif sid=='S22':
  if any(x in n for x in ['agent cli','cli update']):
   v=('MỘT PHẦN','Health/CLI version discovery có thật; chưa có managed agent CLI updater flow tương đương.',None,'DEFER','Không cập nhật CLI tự động trước compatibility/version policy.')
  elif any(x in n for x in ['sign','ký','authenticode','blockmap','sha512','updater']):
   v=('THIẾU','Source chưa có app updater/signature-verification/signing pipeline tương đương; binary ký bên ngoài repo UNKNOWN.','auto_update','ADAPT','Thiết kế signed release + rollback/integrity trước app auto-update.')
  else: v=('MỘT PHẦN','NSIS per-user Windows có config; chưa có packaging đa OS/ARM64 và release rehearsal tương đương.',None,'ADAPT','Chốt x64 Windows installed quality trước mở rộng platform.')
 elif sid=='S23':
  v=('MỘT PHẦN','Có tracing, health và allowlisted diagnostics không logs/paths; thiếu một số crash recovery/submit/dedup và event-loop probes của Orca.',None,'ADAPT','Thêm diagnostics theo lỗi thực và sentinel redaction tests, không upload mặc định.')
 elif sid=='S24':
  v=('THIẾU','Có cleanup scheduler và scheduled handoff send, nhưng chưa có bot platform với identity/runs/connectors/cron/webhook tương đương.','automation','DEFER','Ngoài core coding supervisor; không xây platform bot trước reliability/review.')
 elif sid=='S25':
  v=('THIẾU','Ticket regex Jira/Linear/GitHub không phải connector API; chưa có hosted issues/PR/CI/Slack/Composio/Google integration tương ứng.','integrations','DEFER','Bắt đầu GitHub read-only khi nhu cầu shipping rõ; các connector khác sau đó.')
 elif sid=='S26':
  v=('THIẾU','Tauri native plugins compile-time khác extension host/marketplace/user-installed theme/panel.','plugins','DEFER','API plugin tăng maintenance/security surface; chưa là lợi thế cần sao chép.')
 elif sid=='S27':
  if any(x in n for x in ['site','sitemap','searchable']):
   v=('MỘT PHẦN','Có README/spec/architecture/protocols/release/security docs trong repo; chưa có docs website/search pipeline tương đương.',None,'ADAPT','Giữ docs gần code, thêm user runbooks và publishing đơn giản sau release contract.')
  else: v=('CÓ','Có CONTRIBUTING/SECURITY/architecture/protocol/release và traceability docs; phải kiểm drift bằng source.',None,'ADAPT','Ưu tiên task-based troubleshooting, không tăng docs chỉ để đếm.')
 return v

def main():
 rows=[]; seen={}; inputs={}
 overrides={}
 for file in OVERRIDES:
  p=ROOT/'data'/file
  if p.exists():
   data=json.loads(p.read_text(encoding='utf-8-sig'))
   for item in (data.get('overrides',[]) if isinstance(data,dict) else data):
    overrides[item['name']]=item
 registry_path=ROOT/'data/oc_registry.json'
 registry=json.loads(registry_path.read_text(encoding='utf-8')) if registry_path.exists() else {}
 next_id=max([int(i.split('-')[1]) for i in registry.values()] or [0])+1
 for f in FEEDS:
  p=ROOT/'data'/f
  if not p.exists(): inputs[f]='MISSING';continue
  feed=json.loads(p.read_text(encoding='utf-8-sig'));inputs[f]=len(feed)
  for c in feed:
   assert c['sid'] in TREF and c.get('path') and isinstance(c.get('line'),int), c
   # Exact normalized names dedupe only; overlapping UI and mechanism remain separate capabilities.
   key=c['sid']+'|'+re.sub(r'\s+',' ',c['name'].strip().casefold())
   if key in seen:
    seen[key]['sources'].append({'feed':f,**c});continue
   if key not in registry: registry[key]=f'OC-{next_id:03d}';next_id+=1
   status,notes,negative,decision,reason=assessment(c)
   override=overrides.get(c['name'])
   if override:
    status=override['status'];notes=override['notes'];decision=override['decision'];reason=override['reason']
    negative=override.get('negative_query',negative)
   impact='CAO' if c['sid'] in {'S03','S05','S06','S08','S09','S11','S19','S20','S22'} else 'TRUNG BÌNH' if c['sid'] not in {'S24','S25','S26','S27'} else 'THẤP'
   consequence={'CAO':'Ảnh hưởng khả năng giữ dữ liệu, phục hồi hoặc hoàn tất coding/review an toàn.','TRUNG BÌNH':'Tăng thao tác hoặc giảm khả năng theo dõi nhiều phiên.','THẤP':'Mở rộng hệ sinh thái; chưa chặn workflow coding cốt lõi.'}[impact]
   e=f"[{c['symbol']}](https://github.com/stablyai/orca/blob/{O}/{c['path']}#L{c['line']})"
   group=c.get('group',GROUP[c['sid']])
   if group not in set(GROUP.values()): group=GROUP[c['sid']]
   row={**c,'id':registry[key],'group':group,'sources':[{'feed':f,**c}],'status':status,'orca_evidence':e,'termplex_evidence':tlink(c['sid']),'verification':'STATIC','evidence_label':c.get('evidence_label','UNKNOWN'),'comparison_evidence_label':'INFERRED','impact':impact,'impact_reason':consequence,'notes':notes,'negative_query':negative,'decision':decision,'recommendation_reason':reason,'confidence':'MEDIUM' if status!='UNKNOWN' else 'LOW'}
   if override:
    row['termplex_evidence']=f"`{override['termplex_path']}:{override['termplex_line']}` — `{override['termplex_symbol']}`; TERMPLEX_SHA `{T}`"
    row['reviewed_override']=True
    row['verification']=override.get('verification','STATIC')
    row['comparison_evidence_label']=override.get('comparison_evidence_label','INFERRED')
    row['confidence']=override.get('confidence',row['confidence'])
   seen[key]=row;rows.append(row)
 rows.sort(key=lambda r:(r['sid'],r['id']))
 registry_path.write_text(json.dumps(registry,ensure_ascii=False,indent=2),encoding='utf-8', newline='\n')
 payload={'orca_sha':O,'termplex_sha':T,'method':'Pinned implementation capability feeds; exact-name dedupe only. Granular raw source and release candidates remain separate discovery inventories; not falsely counted as fully verified capabilities. Crosswalk rules in build_comparison.py were reviewed against reports01/04/05/07 and negative-findings matches; runtime not claimed.','inputs':inputs,'count':len(rows),'rows':rows,'summary':{'by_status':dict(Counter(r['status'] for r in rows)),'by_sid':dict(Counter(r['sid'] for r in rows)),'by_group':dict(Counter(r['group'] for r in rows))}}
 (ROOT/'data/orca_capability_inventory.json').write_text(json.dumps(payload,ensure_ascii=False,indent=2),encoding='utf-8', newline='\n')
 (ROOT/'data/gap_analysis.json').write_text(json.dumps(payload,ensure_ascii=False,indent=2),encoding='utf-8', newline='\n')
 assert len({r['id'] for r in rows})==len(rows)
 assert all(r['negative_query'] for r in rows if r['status']=='THIẾU')
 print(json.dumps({k:payload[k] for k in ['count','inputs','summary']},ensure_ascii=False,indent=2))

if __name__=='__main__': main()
