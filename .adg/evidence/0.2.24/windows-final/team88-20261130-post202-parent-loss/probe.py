import ctypes as c
from ctypes import wintypes as w
import hashlib, http.client, json, os, secrets, shutil, socket, struct, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
K = c.WinDLL('kernel32', use_last_error=True)
H, U, P = w.HANDLE, w.DWORD, c.c_void_p

def api(dll, name, result, *args):
    fn = getattr(dll, name)
    fn.restype, fn.argtypes = result, args
    return fn

def ok(value):
    if not value: raise c.WinError(c.get_last_error())
    return value

class Entry(c.Structure):
    _fields_ = [('size', U), ('usage', U), ('pid', U), ('heap', c.c_size_t), ('module', U),
                ('threads', U), ('parent', U), ('priority', w.LONG), ('flags', U), ('exe', w.WCHAR * 260)]

close = api(K,'CloseHandle',w.BOOL,H)
create = api(K,'CreateJobObjectW',H,P,w.LPCWSTR)
settings = api(K,'SetInformationJobObject',w.BOOL,H,c.c_int,P,U)
query_job = api(K,'QueryInformationJobObject',w.BOOL,H,c.c_int,P,U,P)
assign = api(K,'AssignProcessToJobObject',w.BOOL,H,H)
job_member = api(K,'IsProcessInJob',w.BOOL,H,H,c.POINTER(w.BOOL))
open_process = api(K,'OpenProcess',H,U,w.BOOL,U)
exit_code = api(K,'GetExitCodeProcess',w.BOOL,H,c.POINTER(U))
wait = api(K,'WaitForSingleObject',U,H,U)
image_name = api(K,'QueryFullProcessImageNameW',w.BOOL,H,U,w.LPWSTR,c.POINTER(U))
process_times = api(K,'GetProcessTimes',w.BOOL,H,*([c.POINTER(c.c_uint64)]*4))
kill = api(K,'TerminateProcess',w.BOOL,H,U)
snapshot = api(K,'CreateToolhelp32Snapshot',H,U,U)
first, advance = [api(K,'Process32'+x+'W',w.BOOL,H,c.POINTER(Entry)) for x in ('First','Next')]
tcp = api(c.WinDLL('iphlpapi'),'GetExtendedTcpTable',U,P,c.POINTER(U),w.BOOL,U,c.c_int,U)
resume = api(c.WinDLL('ntdll'),'NtResumeProcess',w.LONG,H)

def processes():
    snap = snapshot(2,0)
    if snap == P(-1).value: raise c.WinError(c.get_last_error())
    try:
        e = Entry(); e.size = c.sizeof(e)
        result = {}
        more = first(snap,c.byref(e))
        while more:
            result[e.pid] = (e.parent,e.exe)
            more = advance(snap,c.byref(e))
        return result
    finally: close(snap)

def listeners(port):
    result = []
    for af, stride, offset in ((2,24,8),(23,56,20)):
        size = U(); tcp(None,c.byref(size),False,af,3,0)
        for _ in range(5):
            data = c.create_string_buffer(size.value)
            raw = tcp(data,c.byref(size),False,af,3,0)
            if raw == 0: break
            if raw != 122: raise OSError(raw, 'GetExtendedTcpTable')
        else: raise OSError(raw, 'GetExtendedTcpTable retries')
        for n in range(struct.unpack_from('<I',data)[0]):
            row = 4 + n * stride
            if struct.unpack_from('!H',data,row+offset)[0] != port: continue
            ip = socket.inet_ntop(socket.AF_INET if af==2 else socket.AF_INET6,
                data[row+(4 if af==2 else 0):row+(8 if af==2 else 16)])
            result.append([af,ip,struct.unpack_from('<I',data,row+stride-4)[0]])
    return result

def request(port, path, token=None, pid=None, after_headers=None):
    conn = http.client.HTTPConnection('127.0.0.1',port,timeout=15 if token else .8)
    try:
        if token:
            conn.request('POST', path, '{"drainGraceMs":250}', {'Content-Type':'application/json',
                'x-opencodex-api-key':token,'x-opencodex-restart-expected-pid':str(pid)})
        else: conn.request('GET',path)
        response = conn.getresponse()
        if after_headers is not None:
            after_headers(response.status)
        return [response.status,response.read(65536).decode(errors='replace')]
    except OSError as exc: return [None,str(exc)]
    finally: conn.close()

def run(base, case):
    case_dir = base / case
    case_dir.mkdir()
    now = time.monotonic()
    def log(event, **facts):
        result = dict(ms=round((time.monotonic()-now)*1000),event=event,**facts)
        with (case_dir/'timeline.jsonl').open('a',encoding='utf8') as f: f.write(json.dumps(result)+'\n')
        if event in ('ready','trigger','result','error','cleanup'): print(case,result,flush=True)
    runtime = Path('C:/Users/15119/ocx-team88-restart-20261130-r1/runtime')
    automatic = case.startswith('auto')
    if automatic: runtime = Path(shutil.copytree(runtime,case_dir/'runtime'))
    package = runtime/'opencodex/node_modules/@bitkyc08/opencodex'
    node, bun = runtime/'node/node.exe', runtime/'bun/bun.exe'
    env = {k:os.environ[k] for k in ('SYSTEMROOT','WINDIR','SYSTEMDRIVE','COMSPEC','PATHEXT','OS') if k in os.environ}
    profile, home, client, tmp = (case_dir/n for n in ('profile','H','codex','scratch'))
    for directory in (profile,home,client,tmp,profile/'AppData/Roaming',profile/'AppData/Local'):
        directory.mkdir(parents=True,exist_ok=True)
    env.update({k:str(v) for k,v in dict(HOME=profile,USERPROFILE=profile,OPENCODEX_HOME=home,CODEX_HOME=client,
                TEMP=tmp,TMP=tmp,APPDATA=profile/'AppData/Roaming',LOCALAPPDATA=profile/'AppData/Local',
                PATH=runtime/'node',OPENCODEX_BUN_PATH=bun).items()})
    env['PATH'] += os.pathsep + os.environ['SYSTEMROOT'] + r'\System32'
    token = secrets.token_urlsafe(48)
    env['OPENCODEX_ADMIN_AUTH_TOKEN'] = token
    if not case.endswith('-unsupervised'): env['OCX_DESKTOP_SUPERVISED'] = '1'
    with socket.socket() as sock:
        sock.bind(('127.0.0.1',0)); port = sock.getsockname()[1]
    if listeners(port): raise RuntimeError('selected port already has a listener')
    (home/'config.json').write_text(json.dumps({'port':port,'hostname':'127.0.0.1'}),encoding='utf8')
    job = ok(create(None,None))
    worker = ThreadPoolExecutor(max_workers=1)
    def accounting():
        data=c.create_string_buffer(48)
        ok(query_job(job,1,data,len(data),None))
        total,active,terminated=struct.unpack_from('<III',data,36)
        return dict(total=total,active=active,terminated=terminated)
    handles, exits, previous = {}, {}, None
    try:
        limit = c.create_string_buffer(144)
        struct.pack_into('<I',limit,16,0x2000)
        ok(settings(job,9,limit,len(limit)))
        command = [str(node),str(package/'bin/ocx.mjs'),'start','--port',str(port)]
        outer = case.endswith('outer-gone')
        argv = [sys.executable,__file__,'--wrapper',*command] if outer else command
        with (case_dir/'stdout-stderr.log').open('xb') as output:
            proc = subprocess.Popen(argv,cwd=case_dir,env=env,stdout=output,stderr=subprocess.STDOUT,
                                    stdin=subprocess.DEVNULL,creationflags=4)
        try:
            ok(assign(job,int(proc._handle)))
            if resume(int(proc._handle)) != 0: raise RuntimeError('resume failed')
        except BaseException:
            proc.kill(); proc.wait(timeout=5); raise
        log('launch',command=command,job_breakaway=False,root_pid=proc.pid,port=port,bun_override=str(bun))
        def observe():
            nonlocal previous
            table, rows = processes(), listeners(port)
            for pid,(parent,name) in table.items():
                if pid != proc.pid and not (name.lower() in ('node.exe','bun.exe','bun-baseline.exe') or any(r[2]==pid for r in rows)): continue
                if pid in handles: continue
                handle = open_process(0x101001,False,pid)
                if not handle: continue
                member = w.BOOL()
                if not job_member(handle,job,c.byref(member)) or not member.value:
                    close(handle)
                    if any(r[2]==pid for r in rows):
                        log('uncontained_listener',pid=pid)
                        raise RuntimeError('test port has a listener outside the fixture Job')
                    continue
                image,size = c.create_unicode_buffer(32768),U(32768)
                ticks = [c.c_uint64() for _ in range(4)]
                if not image_name(handle,0,image,c.byref(size)) or not process_times(handle,*(c.byref(t) for t in ticks)):
                    close(handle); continue
                handles[pid] = handle
                log('process',pid=pid,parent=parent,image=image.value,filetime=ticks[0].value,in_job=True)
            for pid,handle in handles.items():
                if pid not in exits and wait(handle,0)==0:
                    code=U(); ok(exit_code(handle,c.byref(code))); exits[pid]=code.value
                    log('exit',pid=pid,code=code.value)
            if rows != previous: log('listeners',rows=rows); previous=rows
            return table,rows
        start = time.monotonic()
        while time.monotonic()-start < 30:
            table,rows = observe()
            if rows and all(r[1] in ('127.0.0.1','::1') and r[2] in handles for r in rows):
                health = request(port,'/healthz')
                if health[0]==200: break
            if proc.poll() is not None: raise RuntimeError(f'root exited before ready: {proc.returncode}')
            time.sleep(.12)
        else: raise RuntimeError('readiness exceeded 30 seconds')
        bp = rows[0][2]; np = table[bp][0]
        if np not in handles or table[np][0] != (proc.pid if outer else os.getpid()):
            raise RuntimeError('unexpected Python/Node/Bun parent chain')
        log('ready',accounting=accounting(),node=np,bun=bp,elapsed_ms=round((time.monotonic()-start)*1000),health=health)
        if case.endswith('-gone'):
            parent = proc.pid if outer else np
            ok(kill(handles[parent],242))
            if wait(handles[parent],5000)!=0 or wait(handles[bp],0)!=258: raise RuntimeError('parent loss precondition failed')
            observe(); log('parent_removed',pid=parent,forced_exit=242)
        trigger = time.monotonic()
        pending = None
        if automatic:
            manifest=package/'package.json'; old=manifest.stat().st_ino; contents=manifest.read_bytes()
            replacement=manifest.with_name('package.probe-replacement.json')
            with replacement.open('xb') as file: file.write(contents)
            os.replace(replacement,manifest); new=manifest.stat().st_ino
            if old==new or contents!=manifest.read_bytes(): raise RuntimeError('manifest replacement precondition failed')
            log('trigger',before_file_id=old,after_file_id=new,sha256=hashlib.sha256(contents).hexdigest())
        else:
            if not any(row[1]=='127.0.0.1' and row[2]==bp for row in listeners(port)):
                raise RuntimeError('restart target is no longer the pinned fixture')
            log('trigger',expected_pid=bp)

            def remove_direct_parent(status):
                log('panel_headers',status=status,node_wait=wait(handles[np],0),bun_wait=wait(handles[bp],0))
                if status != 202:
                    raise RuntimeError(f'panel request returned {status}')
                if wait(handles[np],0) != 258 or wait(handles[bp],0) != 258:
                    raise RuntimeError('original Node and Bun must both be alive after HTTP 202')
                ok(kill(handles[np],242))
                if wait(handles[np],5000) != 0:
                    raise RuntimeError('original Node did not exit')
                code = U()
                ok(exit_code(handles[np],c.byref(code)))
                log('direct_parent_exit',pid=np,code=code.value,bun_wait=wait(handles[bp],0),accounting=accounting())
                if code.value != 242:
                    raise RuntimeError('original Node did not exit with fixture code 242')

            reply=request(port,'/api/system/restart',token,bp,remove_direct_parent)
            log('panel_response',http=reply)
            if reply[0] != 202:
                raise RuntimeError(f'panel request returned {reply[0]}')
        last_status, new_pid = None, None
        reply_seen = automatic or reply[0] == 202
        last_account = accounting()
        until = trigger + (78 if automatic else 35)
        while time.monotonic()<until:
            _,rows=observe()
            stats=accounting()
            if stats!=last_account: log('accounting',**stats); last_account=stats
            if pending is not None and not reply_seen and pending.done():
                reply=pending.result(); log('panel_response',http=reply); reply_seen=True
                if reply[0]!=202: raise RuntimeError(f'panel request returned {reply[0]}')
            if rows and all(r[1] in ('127.0.0.1','::1') and r[2] in handles for r in rows):
                reply=request(port,'/healthz')
                if reply[0]!=last_status: log('health_after_trigger',response=reply); last_status=reply[0]
                if reply[0]==200 and rows[0][2]!=bp: new_pid=rows[0][2]; break
            if reply_seen and bp in exits and accounting()['active']==0:
                for _ in range(12): observe(); time.sleep(.12)
                break
            time.sleep(.18)
        log('result',accounting=accounting(),trigger_ms=round((time.monotonic()-trigger)*1000),node_exit=exits.get(np),
            bun_exit=exits.get(bp),replacement_pid=new_pid,listeners=listeners(port))
    except Exception as exc:
        log('error',first=repr(exc)); raise
    finally:
        close(job)
        worker.shutdown(wait=True)
        remaining=[]
        for pid,handle in handles.items():
            if wait(handle,5000)==0:
                code=U()
                if exit_code(handle,c.byref(code)): exits[pid]=code.value
            else: remaining.append(pid)
            close(handle)
        log('cleanup',remaining_observed_pids=remaining,exits=exits,listeners=listeners(port),home_entries=sorted(p.name for p in home.iterdir()))

if __name__=='__main__':
    if sys.argv[1]=='--wrapper': sys.exit(subprocess.call(sys.argv[2:]))
    run(Path(sys.argv[1]),sys.argv[2])
