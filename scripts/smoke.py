#!/usr/bin/env python3
"""VM-only QEMU boot qualification; never attach host disks or network."""
import argparse
import pathlib
import shutil
import subprocess
import tempfile
import time
import socket
import json
import re
import datetime

ROOT = pathlib.Path(__file__).resolve().parents[1]
REQUIRED = [b'H5K: BOOT v0.3.4', b'H5K: GOP_FOUND', b'H5K: EXIT_BOOT_SERVICES_OK', b'H5K: KERNEL_ENTERED', b'H5K: STACK_OK', b'H5K: MEMORY_MAP_OK', b'H5K: ALLOCATOR_OK', b'H5K: FRAME_RW_REUSE_OK', b'H5K: STACK_CANARY_OK', b'H5K: CPUID_MAX=', b'H5K: GDT_IDT_BREAKPOINT_OK', b'H5K: OWN_PAGING_OK', b'H5K: GUARD_FAULT_OK', b'H5K: USER_SYSCALL_OK', b'H5K: HEAP_ALLOC_FREE_OK', b'H5K: SECURITY_FOUNDATIONS_OK', b'H5K: SHEET_FORMULAS_OK', b'H5K: OFFICE_FORMATS_OK', b'H5K: HI5UI_TOKENS_OK', b'H5K: POINTER_MODEL_OK', b'H5K: DISPLAY_MODEL_OK', b'H5K: SVGA_MODEL_OK', b'H5K: SHELL_LAYOUT_OK', b'H5K: HI5SCRIPT_CORE_OK', b'H5K: HI5SCRIPT_VALUES_GC_OK', b'H5K: HI5SCRIPT_FUNCTIONS_OK', b'H5K: HI5SCRIPT_CLOSURES_EXCEPTIONS_OK', b'H5K: HI5SCRIPT_PROTOTYPES_LIBRARY_OK', b'H5K: HI5SCRIPT_PROMISES_MICROTASKS_OK', b'H5K: HI5SCRIPT_DOM_MODEL_OK', b'H5K: COMPOSITOR_MODEL_OK', b'H5K: WINDOW_REFINEMENT_OK', b'H5K: COOPERATIVE_SCHEDULER_OK', b'H5K: PROCESS_MODEL_OK', b'H5K: RAMFS_OK', b'H5K: HI5FS_MODEL_OK', b'H5K: HI5UPDATE_MODEL_OK', b'H5K: POWER_MODEL_OK', b'H5K: WINDOW_OBJECT_TEST_OK', b'H5K: MSI_CONTAINER_TEST_OK', b'H5K: COMPAT_FORMAT_PROBE_OK', b'H5K: PE_STAGE_OK', b'H5K: PE_IMPORT_KERNEL32_EXITPROCESS_RESOLVED', b'H5K: PE_EXIT_CODE=0x000000000000002a', b'H5K: PE_WINDOWS_FIXTURE_EXECUTED', b'H5K: PE_IMPORT_INVENTORY_OK', b'H5K: PE_RELOC_SELFTEST_OK', b'H5K: PE_RUNTIME_FOUR_IMPORTS_RESOLVED', b'H5K: PE_RUNTIME_EXIT=0x000000000000002a', b'H5K: PE_RUNTIME_EXECUTED', b'H5K: PE_CONSOLE_IMPORTS_RESOLVED', b'H5K: PE_CONSOLE_EXIT=0x000000000000002a', b'H5K: PE_CONSOLE_OUTPUT=Hello from Windows console!', b'H5K: PE_CONSOLE_EXECUTED', b'H5K: PE64_LARGE_CPL3_RX_RO_NX_GUARD_OK', b'H5K: PCI_SCAN_OK', b'H5K: HW8_INVENTORY_OK', b'H5K: DOUBLE_BUFFER_OK', b'H5K: FRAMEBUFFER_OK', b'H5K: DESKTOP_READY', b'H5K: TIMER_IRQ_OK', b'H5K: PE32_DISTINCT_GATES_OK', b'H5K: PE32_CPL3_STDCALL_TEB_OK', b'H5K: PE32_CONTAINMENT_OK', b'H5K: PE32_DLL_EXPORT_TLS_OK', b'H5K: PE32_RUNTIME_OK', b'H5K: SHARED_REGISTRY_ABI_OK', b'H5K: PE32_SPARSE_PAGES_OK', b'H5K: PE32_SPARSE_EXECUTION_OK', b'H5K: PE32_FILES_VM_ABI_OK', b'H5K: PE32_COOPERATIVE_THREADS_OK', b'H5K: PE32_CHILD_PROCESS_OK', b'H5K: PE32_SYNC_OBJECTS_OK', b'H5K: PE32_MSI_NATIVE_ACTION_OK', b'H5K: RUNTIME2_PROCESS_THREAD_SERVICE_OK', b'H5K: RUNTIME2_MAILBOX_WAIT_OK', b'H5K: NATIVE_ELF_MEMORY_OK', b'H5K: NATIVE_ELF_ABI_OK', b'H5K: QUICKJS_NATIVE_CPL3_OK', b'H5K: QUICKJS_DEFERRED_600_JOBS_OK', b'H5K: QUICKJS_DYNAMIC_10000_JOBS_OK', b'H5K: QUICKJS_DYNAMIC_WATCHDOG_OK', b'H5K: QUICKJS_DYNAMIC_MODULE_10000_OK', b'H5K: QUICKJS_DYNAMIC_INFINITE_STOP_OK', b'H5K: QUICKJS_NATIVE_SESSION_OK', b'H5K: HI5SCRIPT_WORKER_WIRE_CPL3_OK', b'H5K: HI5SCRIPT_WORKER_EXEC_CPL3_OK', b'H5K: JS_PERF_NATIVE_CPL3_LOOP_OK', b'H5K: HI5SCRIPT_WORKER_SCALAR_CPL3_OK', b'H5K: HI5SCRIPT_WORKER_DOM_CPL3_OK', b'H5K: HI5SCRIPT_WORKER_SESSION_CPL3_OK', b'H5K: NATIVE_PREEMPTION_OK', b'H5K: NATIVE_ADDRESS_SPACE_OK', b'H5K: NATIVE_IPC_OK', b'H5K: NATIVE_FAULT_ISOLATION_OK', b'H5K: NATIVE_FILE_HANDLE_OK', b'H5K: NATIVE_THREAD_LIFECYCLE_OK', b'H5K: NATIVE_RUNTIME_OK', b'H5K: HYBRID_BROWSER_CPP_TEXT_OK', b'H5K: HYBRID_BROWSER_GIF_BMP_OK', b'H5K: SECURITY2_SESSION_POLICY_OK', b'H5K: NET_FORMAT_TEST_OK', b'H5K: HI5SCRIPT_NATIVE_PAGE_OK', b'H5K: KERNEL_READY']

def validate(data):
    pos = 0
    for marker in REQUIRED:
        found = data.find(marker, pos)
        if found < 0:
            raise ValueError(f'Missing/out-of-order marker: {marker.decode()}')
        pos = found + len(marker)
    if b'H5K: PANIC' in data or b'H5K: EFI_STATUS=' in data or b'H5K: FAIL ' in data:
        raise ValueError('Kernel or boot failure marker present')

def validate_heap(evidence, memory):
    """Require actual reserved heap and preserve the conventional frame accounting."""
    def metric(name):
        m=re.search(rb"H5K: "+name+rb"=0x([0-9a-fA-F]+)",evidence)
        if m is None:
            raise ValueError("missing heap metric: "+name.decode())
        return int(m.group(1),16)
    managed=metric(b"MANAGED_PAGES")
    heap=metric(b"HEAP_RUNTIME_BYTES")
    target=metric(b"HEAP_TARGET_BYTES")
    free=metric(b"HEAP_FREE_FRAME_PAGES")
    tiers=[x*1024*1024 for x in (32,40,64,96,128,192,256,512,768,1024)]
    if heap not in tiers or target not in tiers or heap>target or free+heap//4096>managed:
        raise ValueError("invalid heap tier or physical frame accounting")
    if memory>=2048 and managed>=1024*256 and heap<512*1024*1024:
        raise ValueError("High memory VM heap did not reach 512 MiB")
    if memory>=4096 and managed>=2048*256 and heap<1024*1024*1024:
        raise ValueError("4 GiB VM heap did not reach 1 GiB")
    if memory>=1024 and managed>=512*256 and heap<256*1024*1024:
        raise ValueError("1 GiB VM heap did not reach 256 MiB")
    if memory>=512 and managed>=256*256 and heap<128*1024*1024:
        raise ValueError("512 MiB VM heap did not reach 128 MiB")
    return heap,free

def validate_high_memory_js(evidence, heap):
    if heap < 512*1024*1024:
        return
    if b'H5K: QUICKJS_DYNAMIC_100000_JOBS_OK' not in evidence:
        raise ValueError('100,000-job native Promise chain not qualified')
    expected=128 if heap>=768*1024*1024 else 64
    if f'H5K: WEB_CORE_HIGH_IMAGE_TEST_COUNT=0x{expected:016x}'.encode() not in evidence:
        raise ValueError('High memory image decode/cache test missing')
    start=evidence.find(b'H5K: WEB_CORE_JS_HIGH_MEMORY_BEGIN')
    allocated=evidence.find(b'H5K: WEB_CORE_JS_TEST_ALLOC_BYTES=0x0000000002000000',max(0,start))
    done=evidence.find(b'H5K: WEB_CORE_JS_HIGH_MEMORY_OK',max(0,allocated))
    ready=evidence.find(b'H5K: KERNEL_READY',max(0,done))
    if not 0<=start<allocated<done<ready:
        raise ValueError('High memory JS allocation missing or out of order')

def firmware():
    for code, var in [('/usr/share/OVMF/OVMF_CODE_4M.fd','/usr/share/OVMF/OVMF_VARS_4M.fd'),('/usr/share/OVMF/OVMF_CODE.fd','/usr/share/OVMF/OVMF_VARS.fd')]:
        if pathlib.Path(code).is_file() and pathlib.Path(var).is_file():
            return code, var
    raise SystemExit('Matching non-Secure-Boot OVMF CODE/VARS firmware not found')

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--memory', type=int, default=256)
    parser.add_argument('--smp', type=int, choices=[1,2,4], default=1)
    parser.add_argument('--timeout', type=int, default=60)
    parser.add_argument('--interactive', action='store_true')
    parser.add_argument('--cpu-trace', action='store_true', help='retain bounded QEMU exception trace tail')
    parser.add_argument('--capture-failure', action='store_true', help='retain actual QMP framebuffer if boot qualification fails')
    parser.add_argument('--capture-editor-attempt', action='store_true', help='capture actual framebuffer at the Notepad++ attempt marker')
    parser.add_argument('--storage-image', type=pathlib.Path)
    parser.add_argument('--storage-phase', choices=['create','reopen','recover','archive-create','archive-reopen','registry-create','registry-reopen'])
    parser.add_argument('--account-phase', choices=['create','reopen'])
    parser.add_argument('--hardware-media', type=pathlib.Path)
    parser.add_argument('--hardware-nvme', type=pathlib.Path)
    parser.add_argument('--compat-phase', choices=['create','reopen','chrome','chrome-reopen','installer','installer-reopen'])
    parser.add_argument('--compat-media', type=pathlib.Path)
    parser.add_argument('--display-test', action='store_true')
    parser.add_argument('--preferred-gop', action='store_true')
    parser.add_argument('--cpu', default='qemu64')
    parser.add_argument('--security-test', choices=['available','unavailable'])
    args = parser.parse_args()
    if bool(args.hardware_media)!=bool(args.hardware_nvme): parser.error('hardware media and NVMe image required together')
    if bool(args.compat_media)!=(args.compat_phase in ('create','chrome','installer')):parser.error('Compatibility create/chrome requires media; reopen must not have media')
    phases=sum(bool(x) for x in (args.storage_phase,args.account_phase,args.hardware_media,args.compat_phase))
    if phases!=int(bool(args.storage_image)): parser.error('storage image and exactly one phase required together')
    if args.memory < 128 or args.timeout < 1:
        parser.error('memory must be >=128 MiB and timeout positive')
    code, var = firmware()
    img = ROOT/'dist/hi5os-v0.3.4.img'
    if not img.is_file(): raise SystemExit('Run scripts/build.sh first')
    log = ROOT / 'dist' / (f'hi5compat10-{args.compat_phase}.log' if args.compat_phase else 'hi5hardware8.log' if args.hardware_media else f'hi5security2-{args.account_phase}.log' if args.account_phase else f'hi5fs2-{args.storage_phase}.log' if args.storage_phase else f'boot-{args.memory}m.log')
    log.unlink(missing_ok=True)
    with tempfile.TemporaryDirectory(prefix='hi5os-vm-') as tmp:
        variables = pathlib.Path(tmp)/'vars.fd'
        shutil.copyfile(var, variables)
        cmd = ['qemu-system-x86_64','-machine','q35,accel=tcg','-cpu',args.cpu,'-m',str(args.memory),'-smp',f'{args.smp},sockets=1,cores={args.smp},threads=1' if args.hardware_media else str(args.smp), '-drive',f'if=pflash,format=raw,readonly=on,file={code}', '-drive',f'if=pflash,format=raw,file={variables}', '-drive',f'if=none,id=os,format=raw,readonly=on,file={img}', '-device','qemu-xhci','-device','usb-storage,drive=os,bootindex=1','-vga','std','-nic','none','-monitor','none','-no-reboot','-serial',f'file:{log}']
        trace = pathlib.Path(tmp)/'cpu-trace.log'
        if args.cpu_trace: cmd += ['-d','int','-D',str(trace)]
        if args.storage_image: cmd += ['-drive',f'if=none,id=data,format=raw,file={args.storage_image.resolve()}','-device','ide-hd,bus=ide.1,drive=data,bootindex=2']
        if args.hardware_media: cmd += ['-drive',f'if=none,id=media,format=raw,file={args.hardware_media.resolve()}','-device','ide-hd,bus=ide.2,drive=media','-drive',f'if=none,id=nvme8,format=raw,file={args.hardware_nvme.resolve()}','-device','nvme,drive=nvme8,serial=HI5TEST8']
        if args.compat_media:cmd += ['-drive',f'if=none,id=compatmedia,format=raw,file={args.compat_media.resolve()}','-device','ide-hd,bus=ide.2,drive=compatmedia']
        if args.security_test: cmd += ['-rtc','base=2026-01-02T03:04:05,clock=vm']
        if args.interactive:
            return subprocess.call(cmd)
        qmp = str(pathlib.Path(tmp)/'qmp.sock')
        proc = subprocess.Popen(cmd + ['-display','none','-qmp',f'unix:{qmp},server=on,wait=off'])
        try:
            end = time.monotonic()+args.timeout
            editor_captured=False
            while time.monotonic() < end:
                data = log.read_bytes() if log.exists() else b''
                if args.capture_editor_attempt and not editor_captured and b'H5K: NOTEPADPP_ATTEMPT_FRAMEBUFFER_READY' in data:
                    if b'H5K: NOTEPADPP_ATTEMPT_FRAMEBUFFER_END' in data:
                        raise RuntimeError('Missed editor attempt framebuffer; refusing to label a later desktop screenshot as the attempt')
                    with socket.socket(socket.AF_UNIX) as capture:
                        capture.settimeout(5)
                        capture.connect(qmp)
                        stream = capture.makefile('rwb')
                        json.loads(stream.readline())
                        def editor_call(name, arguments=None):
                            stream.write((json.dumps({'execute':name, **({'arguments':arguments} if arguments else {})})+'\n').encode())
                            stream.flush()
                            while True:
                                reply=json.loads(stream.readline())
                                if 'error' in reply:raise RuntimeError(reply['error'])
                                if 'return' in reply:return reply['return']
                        editor_call('qmp_capabilities')
                        editor_call('stop')
                        try:
                            if b'H5K: NOTEPADPP_ATTEMPT_FRAMEBUFFER_END' in log.read_bytes():
                                raise RuntimeError('Editor attempt screen already ended before QMP stop')
                            shot=ROOT/'dist'/f'notepadpp-attempt-{args.memory}m.ppm'
                            editor_call('screendump',{'filename':str(shot)})
                            if not shot.is_file() or shot.stat().st_size==0:raise RuntimeError('Missing attempt capture')
                            editor_captured=True
                            print('Captured genuine QMP editor attempt framebuffer:',shot,flush=True)
                        finally:
                            editor_call('cont')
                if b'H5K: KERNEL_READY' in data:
                    if args.capture_editor_attempt and not editor_captured:raise RuntimeError('Missing required Notepad++ attempt framebuffer')
                    validate(data)
                    if args.preferred_gop:
                        assert b'GOP_PREFERRED_MODE_READY' in data
                        gw=int(re.search(rb'GOP_WIDTH=0x([0-9a-fA-F]+)',data)[1],16);gh=int(re.search(rb'GOP_HEIGHT=0x([0-9a-fA-F]+)',data)[1],16)
                        assert 1024<=gw<=1920 and 720<=gh<=1080 and gw*gh>=1024*768,(gw,gh)
                    if args.security_test:
                        m=re.search(rb'H5K: CLOCK_EPOCH=0x([0-9a-fA-F]+)',data)
                        expected=int(datetime.datetime(2026,1,2,3,4,5,tzinfo=datetime.timezone.utc).timestamp())
                        if not m or not expected<=int(m.group(1),16)<=expected+30:raise RuntimeError(f'Unexpected VM clock: {m}')
                        if args.security_test=='available' and not any(k in data for k in [b'H5K: ENTROPY_RDSEED',b'H5K: ENTROPY_RDRAND']):raise RuntimeError('Hardware entropy expected')
                        if args.security_test=='unavailable' and b'H5K: ENTROPY_UNAVAILABLE' not in data:raise RuntimeError('Entropy should fail closed')
                    # Exercise real keyboard input and RAM workspace through QMP.
                    with socket.socket(socket.AF_UNIX) as sock:
                        sock.settimeout(5)
                        sock.connect(qmp)
                        stream = sock.makefile('rwb')
                        json.loads(stream.readline())
                        def call(name, args=None):
                            stream.write((json.dumps({'execute':name, **({'arguments':args} if args else {})})+'\n').encode());stream.flush()
                            while True:
                                reply=json.loads(stream.readline())
                                if 'error' in reply: raise RuntimeError(reply['error'])
                                if 'return' in reply:return reply['return']
                        call('qmp_capabilities')
                        shot=ROOT/'dist'/f'desktop-{args.memory}m.ppm'
                        call('screendump',{'filename':str(shot)})
                        if args.compat_phase:
                            def action(key,marker,timeout=90):
                                prior=len(log.read_bytes())
                                call('human-monitor-command',{'command-line':'sendkey '+key})
                                deadline=time.monotonic()+timeout
                                while time.monotonic()<deadline:
                                    tail=log.read_bytes()[prior:]
                                    if marker in tail:return tail
                                    if args.compat_phase in ('chrome','chrome-reopen','installer','installer-reopen') and any(err in tail for err in (b'TRANSFER_ERROR|',b'AHCI_DATA_DMA_BLOCKED',b'COMPAT10_REJECTED',b'COMPAT101_NAMESPACE_REJECTED',b'WC56_REJECTED|',b'CHROME_MANUAL_REJECTED|')):
                                        raise RuntimeError(f'Chrome guest command rejected: {tail[-5000:]!r}')
                                    if proc.poll() is not None:raise RuntimeError('Compatibility guest exited')
                                    time.sleep(.05)
                                raise RuntimeError(f'Missing compatibility marker {marker!r}: {log.read_bytes()[prior:][-3000:]!r}')
                            def command(cmd,marker,timeout=120):
                                for ch in cmd:
                                    key={' ':'spc',';':'semicolon','.':'dot','/':'slash','-':'minus',':':'shift-semicolon'}.get(ch,ch)
                                    call('human-monitor-command',{'command-line':'sendkey '+key});time.sleep(.16)
                                return action('ret',marker,timeout)
                            action('f2',b'GUI_FILES_OPEN');action('ctrl-h',b'HI5FS_EXPLORER')
                            if args.compat_phase in ('installer','installer-reopen'):
                                if args.compat_phase=='installer':
                                    command('init',b'HI5FS_MOUNTED')
                                    command('getmedia chrome.msi; documents/chrome.msi',b'TRANSFER_IMPORTED',timeout=1200)
                                    command('wininit chrome',b'COMPAT101_NAMESPACE_READY')
                                    command('msiplan chrome; documents/chrome.msi',b'WC5_PLAN_OK',timeout=900)
                                    command('msiprepare chrome; documents/chrome.msi',b'WC6_STAGED',timeout=1200)
                                    tail=command('chromeinstall',b'CHROME_MANUAL_REPORT_SAVED',timeout=1200)
                                    assert b'CHROME_MANUAL_SOURCE_VERIFIED' in tail and b'CHROME_MANUAL_ATTEMPT_BEGIN' in tail
                                    assert b'CHROME_FULL_RESOURCE_SOURCE_OK' in tail and b'CHROME_RAW_ENTRY=' in tail
                                    assert b'CHROME_MANUAL_ATTEMPT_OK' in tail
                                else:
                                    command('mount',b'HI5FS_MOUNTED')
                                    # Re-run the exact same staged installer, without importing again.
                                    tail=command('chromeinstall',b'CHROME_MANUAL_REPORT_SAVED',timeout=1200)
                                    assert b'CHROME_MANUAL_SOURCE_VERIFIED' in tail and b'CHROME_MANUAL_ATTEMPT_OK' in tail
                                    assert b'CHROME_API_COMPLETED|KERNEL32.dll|TryAcquireSRWLockExclusive' in tail
                                    assert b'CHROME_VM_ALLOC_SUCCESS' in tail
                                    assert b'CHROME_ARCH_X86_ON_X64_OK' in tail
                                command('msistatus chrome',b'COMPAT102_MSI_ABSENT')
                                command('open wincompat/chrome/installer-attempt.txt',b'HI5FS_FILE_READ')
                                command('check',b'HI5FS_CHECK_OK',timeout=900)
                                call('screendump',{'filename':str(ROOT/'dist'/f'chrome-{args.compat_phase}.ppm')})
                                call('quit');proc.wait(timeout=10);assert proc.returncode==0
                                print(f'PASS: native Hi5Explorer staged installer attempt and report ({args.compat_phase}); not an MSI installation',flush=True)
                                return
                            if args.compat_phase in ('chrome','chrome-reopen'):
                                import os
                                expected=os.environ['CHROME_SHA256'].encode()
                                size=int(os.environ['CHROME_SIZE'])
                                if args.compat_phase=='chrome':
                                    command('init',b'HI5FS_MOUNTED')
                                    tail=command('getmedia chrome.msi; documents/chrome.msi',b'TRANSFER_IMPORTED',timeout=1200)
                                    assert ('HW8_TRANSFER_BYTES=0x%016x'%size).encode() in tail
                                else:
                                    command('mount',b'HI5FS_MOUNTED')
                                tail=command('pkginspect documents/chrome.msi',b'COMPAT10_CFB_PREFLIGHT_OK',timeout=900)
                                assert b'COMPAT10_FILE_SHA256='+expected in tail
                                assert ('COMPAT10_CFB_STREAMS=0x%016x'%int(os.environ['CHROME_STREAMS'])).encode() in tail
                                assert ('COMPAT10_CFB_LARGEST=0x%016x'%int(os.environ['CHROME_LARGEST'])).encode() in tail
                                if args.compat_phase=='chrome':
                                    command('wininit chrome',b'COMPAT101_NAMESPACE_READY')
                                    tail=command('msiapply chrome; documents/chrome.msi',b'COMPAT102_MSI_REJECTED')
                                    time.sleep(.2)
                                    assert b'Registry-only MSI must be at most 1 MiB' in log.read_bytes()
                                command('msiplan chrome; documents/chrome.msi',b'WC5_PLAN_OK',timeout=900)
                                if args.compat_phase=='chrome':
                                    command('msiactions chrome; documents/chrome.msi',b'WC56_REJECTED|')
                                    assert b'Not an approved declarative action profile' in log.read_bytes()
                                    command('msiprepare chrome; documents/chrome.msi',b'WC6_STAGED',timeout=1200)
                                    command('getmedia action.msi; documents/action.msi',b'TRANSFER_IMPORTED')
                                    command('getmedia badact.msi; documents/badact.msi',b'TRANSFER_IMPORTED')
                                    command('wininit action',b'COMPAT101_NAMESPACE_READY')
                                    command('msiactions action; documents/badact.msi',b'WC56_REJECTED|')
                                    command('msistatus action',b'COMPAT102_MSI_ABSENT')
                                    command('msiactions action; documents/action.msi',b'WC6_ACTIONS_COMMITTED')
                                command('msistatus chrome',b'COMPAT102_MSI_ABSENT')
                                command('msistatus action',b'COMPAT102_MSI_PRESENT')
                                tail=command('msiget action; hkcu/software/hi5fixture; version',b'COMPAT102_MSI_READ')
                                assert b'COMPAT102_MSI_DWORD=0x000000000000002a' in tail
                                command('msiregprobe action',b'WC6_LIVE_REGISTRY_OK')
                                command('check',b'HI5FS_CHECK_OK',timeout=900)
                                action('f8',b'GUI_BROWSER_OPEN')
                                call('screendump',{'filename':str(ROOT/'dist'/f'chrome-{args.compat_phase}.ppm')})
                                call('quit');proc.wait(timeout=10);assert proc.returncode==0
                                print(f'PASS: Chrome package ingress/action inventory, staged payloads and restricted registry fixture ({args.compat_phase}); Chrome not executed',flush=True)
                                return
                            if args.compat_phase=='create':
                                command('init',b'HI5FS_MOUNTED')
                                command('getmedia 7za.exe; documents/7za.exe',b'TRANSFER_IMPORTED')
                                command('getmedia bad.exe; documents/bad.exe',b'TRANSFER_IMPORTED')
                                command('getmedia test.msi; documents/test.msi',b'TRANSFER_IMPORTED')
                                command('pkginspect documents/test.msi',b'COMPAT10_CFB_PREFLIGHT_OK')
                                assert b'COMPAT10_CFB_LARGEST=0x0000000000500011' in log.read_bytes()
                                command('pkginspect documents/7za.exe',b'COMPAT10_PE_PREFLIGHT_OK')
                                command('pkginstall documents/bad.exe',b'COMPAT10_REJECTED')
                                command('pkgstatus',b'COMPAT10_NOT_INSTALLED')
                                command('pkginstall documents/7za.exe',b'COMPAT10_INSTALLED_FROM_FILE')
                                command('getmedia h5gui.exe; documents/h5gui.exe',b'TRANSFER_IMPORTED')
                                command('pkggraph documents/h5gui.exe',b'COMPAT101_GRAPH_REJECTED')
                                command('getmedia h5dll.dll; documents/h5dll.dll',b'TRANSFER_IMPORTED')
                                tail=command('pkggraph documents/h5gui.exe',b'COMPAT101_GRAPH_OK')
                                assert b'COMPAT101_GRAPH_MODULES=0x0000000000000002' in tail and b'COMPAT101_GRAPH_LOCAL=0x0000000000000001' in tail
                                tail=command('pkgrungui documents/h5gui.exe',b'COMPAT101_DISK_GUI_EXECUTED')
                                assert b'GUI_PE_DLL_EXECUTED' in tail and b'GUI_PE_EXIT=0x000000000000002a' in tail
                                command('pkgrungui documents/bad.exe',b'COMPAT101_GRAPH_REJECTED')
                                command('wininit alpha',b'COMPAT101_NAMESPACE_READY')
                                command('wininit beta',b'COMPAT101_NAMESPACE_READY')
                                command('winpath alpha; c:/program files',b'COMPAT101_PATH_RESOLVED')
                                command('winwrite alpha; c:/temp/one.txt; hello',b'COMPAT101_FILE_WRITTEN')
                                command('regset alpha; hkcu/software/test; version; dword:42',b'COMPAT101_REGISTRY_SAVED')
                                command('regset alpha; hklm/software/test; label; sz:private',b'COMPAT101_REGISTRY_SAVED')
                                command('getmedia regtest.msi; documents/regtest.msi',b'TRANSFER_IMPORTED')
                                command('msiapply beta; documents/test.msi',b'COMPAT102_MSI_REJECTED')
                                command('msistatus beta',b'COMPAT102_MSI_ABSENT')
                                tail=command('msiapply alpha; documents/regtest.msi',b'COMPAT102_MSI_INSTALLED')
                                assert b'COMPAT102_MSI_VALUES=0x0000000000000002' in tail
                                command('msiapply alpha; documents/regtest.msi',b'COMPAT102_MSI_REJECTED')
                            else:
                                command('pkgstatus',b'COMPAT10_INSTALLED')
                            tail=command('winread alpha; c:/temp/one.txt',b'COMPAT101_FILE_READ')
                            assert b'COMPAT101_FILE_BYTES=0x0000000000000005' in tail
                            tail=command('regget alpha; hkcu/software/test; version',b'COMPAT101_REGISTRY_READ')
                            assert b'COMPAT101_REGISTRY_DWORD=0x000000000000002a' in tail
                            command('winread beta; c:/temp/one.txt',b'COMPAT101_NAMESPACE_REJECTED')
                            command('regget beta; hkcu/software/test; version',b'COMPAT101_NAMESPACE_REJECTED')
                            command('winwrite alpha; c:/../notes.txt; blocked',b'COMPAT101_NAMESPACE_REJECTED')
                            command('msistatus alpha',b'COMPAT102_MSI_PRESENT')
                            tail=command('msiget alpha; hkcu/software/hi5fixture; version',b'COMPAT102_MSI_READ')
                            assert b'COMPAT102_MSI_DWORD=0x000000000000002a' in tail
                            command('msistatus beta',b'COMPAT102_MSI_ABSENT')
                            if args.compat_phase=='reopen':
                                command('msiremove alpha',b'COMPAT102_MSI_REMOVED')
                                command('msistatus alpha',b'COMPAT102_MSI_ABSENT')
                                command('regget alpha; hkcu/software/test; version',b'COMPAT101_REGISTRY_READ')
                                command('winread alpha; c:/temp/one.txt',b'COMPAT101_FILE_READ')
                                command('msiapply alpha; documents/regtest.msi',b'COMPAT102_MSI_INSTALLED')
                            command('check',b'HI5FS_CHECK_OK')
                            action('f4',b'GUI_TERMINAL_OPEN')
                            tail=command('7za -h',b'SHELL_7ZIP_RETURNED')
                            assert b'SEVENZIP_HELP_OK' in tail and b'TRIAL_EXIT=0x0000000000000000' in tail
                            if args.compat_phase=='reopen':
                                action('f2',b'GUI_FILES_OPEN')
                                command('pkgremove',b'COMPAT10_REMOVED')
                                command('pkgstatus',b'COMPAT10_NOT_INSTALLED')
                                action('f4',b'GUI_TERMINAL_OPEN')
                                command('7za -h',b'SHELL_7ZIP_BLOCKED')
                                action('f2',b'GUI_FILES_OPEN')
                                command('pkgrepair documents/7za.exe',b'COMPAT10_REPAIRED')
                                command('pkgstatus',b'COMPAT10_INSTALLED')
                                action('f4',b'GUI_TERMINAL_OPEN')
                                tail=command('7za -h',b'SHELL_7ZIP_RETURNED')
                                assert b'SEVENZIP_HELP_OK' in tail and b'TRIAL_EXIT=0x0000000000000000' in tail
                            # Explicitly share a native file with the pinned interactive guest.
                            # The RAM bridge must read back exact bytes; native storage remains intact.
                            if args.compat_phase=='create':
                                action('f2',b'GUI_FILES_OPEN')
                                command('mkdir documents/hi5share',b'HI5FS_TRANSACTION_OK')
                                command('write documents/hi5share/sample.txt; hello',b'HI5FS_TRANSACTION_OK')
                                action('f12',b'GUI_STORE_OPEN')
                                tail=action('h',b'STORE_GUI_LAUNCHED',timeout=120)
                                assert b'COMPAT103_SHARED_FILES=0x0000000000000001' in tail
                                assert b'COMPAT103_SHARED_BYTES=0x0000000000000005' in tail
                                assert b'COMPAT103_SHARE_READBACK_OK' in tail
                                # Exercise real list activation; navigation success is not assumed.
                                # If the application terminates, the desktop must display the retained report.
                                probe_start=len(log.read_bytes())
                                stopped=False
                                for key,marker in [('home',b'GUI_LIST_SELECTED'),('down',b'GUI_LIST_SELECTED'),('ret',b'GUI_LIST_ROWS')]:
                                    prior=len(log.read_bytes())
                                    call('human-monitor-command',{'command-line':'sendkey '+key})
                                    deadline=time.monotonic()+30
                                    while time.monotonic()<deadline:
                                        tail=log.read_bytes()[prior:]
                                        if any(k in tail for k in (b'COMPAT103_EXIT_REPORT_VISIBLE',b'COMPAT1041_MESSAGE_VISIBLE',b'COMPAT1041_DIALOG_VISIBLE',marker)):break
                                        if proc.poll() is not None:raise RuntimeError('Compatibility guest exited during GUI probe')
                                        time.sleep(.05)
                                    else:raise RuntimeError(f'No GUI evidence after {key}: {tail[-3000:]!r}')
                                    time.sleep(.5)
                                    stopped=b'COMPAT103_EXIT_REPORT_VISIBLE' in log.read_bytes()[probe_start:]
                                    if stopped or any(m in log.read_bytes()[probe_start:] for m in (b'COMPAT1041_MESSAGE_VISIBLE',b'COMPAT1041_DIALOG_VISIBLE')):break
                                evidence=log.read_bytes()[probe_start:]
                                assert b'COMPAT103_KEYSTATE=' in evidence, 'GetKeyState path not exercised'
                                assert b'TRIAL_UNSUPPORTED|USER32.dll|GetKeyState' not in evidence, 'GetKeyState remains unsupported'
                                assert b'COMPAT104_WATCH_OPEN' in evidence, 'Directory watch did not open'
                                assert b'TRIAL_UNSUPPORTED|KERNEL32.dll|FindFirstChangeNotificationW' not in evidence
                                assert b'COMPAT1041_COLUMN_READ' in evidence, 'Previously failing LVM_GETCOLUMNW must complete'
                                assert b'TRIAL_UNSUPPORTED_NATIVE_CONTROL_MESSAGE=0x000000000000105f' not in evidence
                                if stopped:
                                    assert b'ORIGINAL_GUI_LIVE_END=' in evidence and b'COMPAT103_LIVE_ERROR=' in evidence and b'COMPAT103_LIVE_RIP=' in evidence
                                    print('GUI navigation stopped; diagnostic captured (navigation not qualified)',flush=True)
                                else:
                                    action('ctrl-esc',b'GUI_HOME')
                                    print('GUI navigation did not terminate; listing/modal evidence:',flush=True)
                                    print('\n'.join(line.decode(errors='replace') for line in evidence.splitlines() if b'GUI_LIST_ROW|' in line or b'COMPAT1041_' in line),flush=True)
                                action('f2',b'GUI_FILES_OPEN')
                                command('check',b'HI5FS_CHECK_OK')
                                # Direct native handles must exceed the old 256 KiB RAM-file limit.
                                command('mkpattern documents/hi5share/large.bin; 524305',b'HI5FS_TRANSACTION_OK')
                                action('f12',b'GUI_STORE_OPEN')
                                tail=action('j',b'STORE_GUI_LAUNCHED',timeout=120)
                                assert b'COMPAT104_NATIVE_FILES=0x0000000000000002' in tail
                                assert b'COMPAT104_NATIVE_SIZE=0x0000000000080011' in tail
                                assert b'COMPAT104_NATIVE_READ_BYTES=0x0000000000000040' in tail
                                assert b'COMPAT104_NATIVE_HANDLE_OK' in tail
                                probe_start=len(log.read_bytes())
                                stopped=False
                                for key,marker in [('home',b'GUI_LIST_SELECTED'),('down',b'GUI_LIST_SELECTED'),('ret',b'GUI_LIST_ROWS')]:
                                    prior=len(log.read_bytes())
                                    call('human-monitor-command',{'command-line':'sendkey '+key})
                                    deadline=time.monotonic()+30
                                    while time.monotonic()<deadline:
                                        tail=log.read_bytes()[prior:]
                                        if any(k in tail for k in (b'COMPAT103_EXIT_REPORT_VISIBLE',b'COMPAT1041_MESSAGE_VISIBLE',b'COMPAT1041_DIALOG_VISIBLE',marker)):break
                                        if proc.poll() is not None:raise RuntimeError('Compatibility guest exited during native GUI probe')
                                        time.sleep(.05)
                                    else:raise RuntimeError(f'No native GUI evidence after {key}: {tail[-3000:]!r}')
                                    time.sleep(.5)
                                    stopped=b'COMPAT103_EXIT_REPORT_VISIBLE' in log.read_bytes()[probe_start:]
                                    if stopped or any(m in log.read_bytes()[probe_start:] for m in (b'COMPAT1041_MESSAGE_VISIBLE',b'COMPAT1041_DIALOG_VISIBLE')):break
                                evidence=log.read_bytes()[probe_start:]
                                assert b'COMPAT104_WATCH_OPEN' in evidence
                                assert b'COMPAT1041_COLUMN_READ' in evidence
                                if stopped:
                                    assert b'ORIGINAL_GUI_LIVE_END=' in evidence and b'COMPAT103_LIVE_ERROR=' in evidence and b'COMPAT103_LIVE_RIP=' in evidence
                                    print('Native GUI navigation stopped; diagnostic captured (navigation not qualified)',flush=True)
                                else:
                                    print('Native GUI navigation did not terminate; listing evidence:', flush=True)
                                    print('\n'.join(line.decode(errors='replace') for line in evidence.splitlines() if b'GUI_LIST_ROW|' in line),flush=True)
                                    action('ctrl-esc',b'GUI_HOME')
                                action('f2',b'GUI_FILES_OPEN')
                                command('check',b'HI5FS_CHECK_OK')
                                # Reproduce Computer activation and both toolbar operations on fresh
                                # isolated sessions; keep actual screenshots and classify outcomes.
                                def metric_pair(name):
                                    m=re.findall(rb'H5K: '+name+rb'=0x([0-9a-fA-F]+)',log.read_bytes())
                                    assert m, name
                                    v=int(m[-1],16)
                                    return v>>32,v&0xffffffff
                                def move_to(x,y):
                                    for _ in range(40):
                                        px,py=metric_pair(b'COMPAT1041_POINTER')
                                        if abs(px-x)<=3 and abs(py-y)<=3:return
                                        dx=max(-80,min(80,x-px));dy=max(-80,min(80,y-py))
                                        call('human-monitor-command',{'command-line':f'mouse_move {dx} {dy}'})
                                        time.sleep(.18)
                                    raise RuntimeError(f'Pointer did not reach target {(x,y)}: {metric_pair(b"COMPAT1041_POINTER")}')
                                for name in ('computer','add','extract'):
                                    action('f12',b'GUI_STORE_OPEN')
                                    action('g',b'STORE_GUI_LAUNCHED',timeout=120)
                                    start=len(log.read_bytes())
                                    if name=='computer':
                                        action('home',b'GUI_LIST_SELECTED')
                                        call('human-monitor-command',{'command-line':'sendkey ret'})
                                    else:
                                        # Actual toolbar hit-test; do not substitute API calls.
                                        ox,oy=metric_pair(b'COMPAT1041_GUI_ORIGIN')
                                        move_to(ox+(32 if name=='add' else 96),oy+50)
                                        call('human-monitor-command',{'command-line':'mouse_button 1'})
                                        time.sleep(.2)
                                        call('human-monitor-command',{'command-line':'mouse_button 0'})
                                    time.sleep(2)
                                    evidence=log.read_bytes()[start:]
                                    if name!='computer':
                                        assert any(k in evidence for k in (b'COMPAT1041_TOOLBAR_COMMAND=',b'COMPAT1041_TOOLBAR_DISABLED=')), f'Toolbar not reached: {name}'
                                    else:
                                        assert b'GUI_LIST_NOTIFY=' in evidence, 'Computer activation did not dispatch'
                                    if b'COMPAT103_EXIT_REPORT_VISIBLE' in evidence:outcome='runtime stopped'
                                    elif b'COMPAT1041_DIALOG_VISIBLE' in evidence:outcome='modal dialog displayed'
                                    elif b'COMPAT1041_MESSAGE_VISIBLE' in evidence:outcome='message box displayed'
                                    elif b'COMPAT1041_TOOLBAR_DISABLED=' in evidence:outcome='button disabled'
                                    else:outcome='action dispatched, functional result unqualified'
                                    print(f'COMPAT1041 {name}: {outcome}',flush=True)
                                    call('screendump',{'filename':str(ROOT/'dist'/f'hi5compat1041-{name}.ppm')})
                                    if b'COMPAT103_EXIT_REPORT_VISIBLE' not in evidence:
                                        action('ctrl-esc',b'GUI_HOME')
                                    action('f2',b'GUI_FILES_OPEN')
                                    command('check',b'HI5FS_CHECK_OK')
                            call('screendump',{'filename':str(ROOT/'dist'/f'hi5compat10-{args.compat_phase}.ppm')})
                            call('quit');proc.wait(timeout=10);assert proc.returncode==0
                            print(f'PASS: actual pinned official 7-Zip install lifecycle {args.compat_phase}',flush=True)
                            return
                        if args.hardware_media:
                            def metric(name):
                                m=re.search(rb'H5K: '+name+rb'=0x([0-9a-fA-F]+)',data)
                                assert m, name
                                return int(m.group(1),16)
                            assert metric(b'HW8_AHCI_COUNT')>=1 and metric(b'HW8_XHCI_COUNT')>=1 and metric(b'HW8_NVME_COUNT')>=1
                            assert metric(b'HW8_ACTIVE_CPUS')==1
                            assert metric(b'HW8_PACKAGE_LOGICAL')==args.smp, 'CPUID package topology mismatch'
                            def action(key,marker,timeout=15):
                                prior=len(log.read_bytes())
                                call('human-monitor-command',{'command-line':'sendkey '+key})
                                deadline=time.monotonic()+timeout
                                while time.monotonic()<deadline:
                                    if marker in log.read_bytes()[prior:]:return
                                    if proc.poll() is not None:raise RuntimeError('Hardware guest exited')
                                    time.sleep(.05)
                                raise RuntimeError(f'Missing hardware marker {marker!r}: {log.read_bytes()[prior:][-3000:]!r}')
                            def command(cmd,marker,timeout=120):
                                for ch in cmd:
                                    key={' ':'spc',';':'semicolon','.':'dot','/':'slash','-':'minus'}.get(ch,ch)
                                    call('human-monitor-command',{'command-line':'sendkey '+key});time.sleep(.16)
                                action('ret',marker,timeout)
                            action('ctrl-alt-h',b'HW8_DEVICE_MANAGER_OPEN')
                            action('r',b'HW8_INVENTORY_OK')
                            call('human-monitor-command',{'command-line':'sendkey pgdn'});time.sleep(.25)
                            call('screendump',{'filename':str(ROOT/'dist'/'hi5hardware8.ppm')})
                            action('esc',b'GUI_HOME')
                            action('2',b'GUI_FILES_OPEN');action('ctrl-h',b'HI5FS_EXPLORER')
                            command('init',b'HI5FS_MOUNTED')
                            command('transfer',b'TRANSFER_LIST_OK')
                            command('getmedia big.bin; documents/import.bin',b'TRANSFER_IMPORTED')
                            assert b'HW8_TRANSFER_BYTES=0x0000000000800011' in log.read_bytes()
                            command('check',b'HI5FS_CHECK_OK')
                            call('screendump',{'filename':str(ROOT/'dist'/'hi5hardware8-transfer.ppm')})
                            call('quit');proc.wait(timeout=10);assert proc.returncode==0
                            print('PASS: actual PCI AHCI/xHCI/NVMe inventory and native 8 MiB FAT32 streamed import',flush=True)
                            return
                        if args.account_phase:
                            # Disposable test account; never use personal credentials.
                            assert any(m in data for m in (b'ENTROPY_RDSEED',b'ENTROPY_RDRAND')), 'Hardware entropy required'
                            def send(key):
                                result=call('human-monitor-command',{'command-line':'sendkey '+key})
                                if result and ('invalid' in result.lower() or 'error' in result.lower()):raise RuntimeError('QMP key injection failed')
                                time.sleep(.16)
                            def await_fresh(prior,marker,timeout=90):
                                deadline=time.monotonic()+timeout
                                while time.monotonic()<deadline:
                                    tail=log.read_bytes()[prior:]
                                    if marker in tail:return tail
                                    if proc.poll() is not None:raise RuntimeError('Account guest exited')
                                    time.sleep(.05)
                                raise RuntimeError(f'Missing account marker {marker!r}: {log.read_bytes()[prior:][-3000:]!r}')
                            def action(key,marker,timeout=90):
                                prior=len(log.read_bytes());send(key);return await_fresh(prior,marker,timeout)
                            def type_text(value):
                                for ch in value:send(ch)
                            password='testpass12345'
                            if args.account_phase=='create':
                                assert b'ACCOUNT_SETUP_READY' in data
                                send('ret');type_text('testuser');send('ret');type_text('testpc');send('ret')
                                type_text(password);send('ret');type_text(password);send('ret')
                                action('ret',b'ACCOUNT_CREATED')
                                type_text('wrong')
                                tail=action('ret',b'ACCOUNT_LOGIN_REJECTED')
                                assert b'SECURITY2_LOGIN_BACKOFF_TICKS=0x000000000000012c' in tail
                                action('ret',b'SECURITY2_LOGIN_BACKOFF_BLOCKED',2)
                                time.sleep(3.2)
                                type_text('wrong')
                                tail=action('ret',b'ACCOUNT_LOGIN_REJECTED')
                                assert b'SECURITY2_LOGIN_BACKOFF_TICKS=0x0000000000000258' in tail
                                time.sleep(6.2)
                            else:
                                assert b'ACCOUNT_LOGIN_READY' in data
                            # Locked desktop must not dispatch application shortcuts.
                            prior=len(log.read_bytes());send('f5');time.sleep(.3)
                            assert b'GUI_NOTEPAD_OPEN' not in log.read_bytes()[prior:]
                            tail=action('ctrl-alt-o',b'HW8_LOCKED_SHORTCUT_BLOCKED',5)
                            assert b'GUI_OFFICE_OPEN' not in tail
                            type_text(password);action('ret',b'ACCOUNT_LOGIN_OK')
                            action('ctrl-alt-o',b'GUI_OFFICE_OPEN')
                            action('ctrl-alt-s',b'SECURITY2_DASHBOARD_OPEN')
                            call('screendump',{'filename':str(ROOT/'dist'/f'hi5security2-{args.account_phase}.ppm')})
                            action('f12',b'GUI_STORE_OPEN')
                            action('u',b'SECURITY2_ADMIN_ALLOWED')
                            action('ctrl-shift-l',b'ACCOUNT_LOCKED')
                            prior=len(log.read_bytes());send('f5');time.sleep(.3)
                            assert b'GUI_NOTEPAD_OPEN' not in log.read_bytes()[prior:]
                            tail=action('ctrl-alt-o',b'HW8_LOCKED_SHORTCUT_BLOCKED',5)
                            assert b'GUI_OFFICE_OPEN' not in tail
                            type_text(password);action('ret',b'ACCOUNT_LOGIN_OK')
                            assert password.encode() not in log.read_bytes(),'Test password leaked to serial'
                            call('quit');proc.wait(timeout=10)
                            assert proc.returncode==0
                            print(f'PASS: Hi5Security2 actual account {args.account_phase}, lock, sign-in and admin gate',flush=True)
                            return
                        if args.storage_phase:
                            def fresh_key(key,marker,timeout=15):
                                prior=len(log.read_bytes())
                                call('human-monitor-command',{'command-line':'sendkey '+key})
                                deadline=time.monotonic()+timeout
                                while time.monotonic()<deadline:
                                    if marker in log.read_bytes()[prior:]:return
                                    if proc.poll() is not None:raise RuntimeError('Guest exited during storage test')
                                    time.sleep(.1)
                                raise RuntimeError(f'Missing storage marker {marker!r}: {log.read_bytes()[prior:][-3000:]!r}')
                            def command(cmd,marker,timeout=120):
                                for ch in cmd:
                                    key={' ':'spc',';':'semicolon','.':'dot','/':'slash','-':'minus'}.get(ch,ch)
                                    call('human-monitor-command',{'command-line':'sendkey '+key});time.sleep(.16)
                                fresh_key('ret',marker,timeout)
                            fresh_key('2',b'GUI_FILES_OPEN')
                            fresh_key('ctrl-h',b'HI5FS_EXPLORER')
                            if args.storage_phase=='archive-create':
                                command('init',b'HI5FS_MOUNTED')
                                command('write /users/local/documents/archive-test.txt; hello',b'HI5FS_TRANSACTION_OK')
                                command('select /users/local/documents/archive-test.txt',b'DESKTOP2_FILE_SELECTED')
                                fresh_key('ctrl-shift-a',b'NATIVE_APP_OPEN=Hi5Archive')
                                fresh_key('ctrl-n',b'HI5ARCHIVE_ZIP_CREATED',timeout=120)
                                fresh_key('ret',b'HI5ARCHIVE_OPEN_OK')
                                call('screendump',{'filename':str(ROOT/'dist'/'hi5archive-zip.ppm')})
                                fresh_key('ctrl-e',b'HI5ARCHIVE_EXTRACT_OK',timeout=120)
                                fresh_key('ctrl-o',b'HI5FS_EXPLORER')
                                command('select /users/local/documents/archive-test.txt',b'DESKTOP2_FILE_SELECTED')
                                fresh_key('ctrl-shift-a',b'NATIVE_APP_OPEN=Hi5Archive')
                                fresh_key('ctrl-t',b'HI5ARCHIVE_TAR_CREATED')
                                fresh_key('ret',b'HI5ARCHIVE_OPEN_OK')
                                fresh_key('ctrl-e',b'HI5ARCHIVE_EXTRACT_OK')
                                fresh_key('ctrl-o',b'HI5FS_EXPLORER')
                                command('check',b'HI5FS_CHECK_OK')
                            elif args.storage_phase=='registry-create':
                                command('init',b'HI5FS_MOUNTED')
                                command('wininit regprobe',b'COMPAT101_NAMESPACE_READY')
                                command('regliveprobe regprobe; write',b'LIVE_REGISTRY_COMMITTED')
                                command('mkdir documents/hi5share',b'HI5FS_TRANSACTION_OK')
                                command('mkpattern documents/hi5share/large.bin; 8388625',b'HI5FS_TRANSACTION_OK',timeout=180)
                                command('pe32nativefile',b'PE32_NATIVE_LARGE_FILE_OK',timeout=180)
                                command('pe32diskprobe prepare',b'PE32_DISK_FIXTURE_COMMITTED',timeout=180)
                                command('pe32diskprobe run',b'PE32_DISK_DEMAND_EXECUTION_OK',timeout=180)
                                command('wininit fileprobe',b'COMPAT101_NAMESPACE_READY')
                                command('pe32persist write',b'PE32_PERSIST_REMOUNT_OK',timeout=180)
                                command('pe32persist read',b'PE32_PERSIST_REMOUNT_OK',timeout=180)
                                command('regliveprobe regprobe; read',b'LIVE_REGISTRY_REOPEN_OK')
                                command('check',b'HI5FS_CHECK_OK')
                            elif args.storage_phase=='registry-reopen':
                                command('check',b'HI5FS_CHECK_OK')
                                command('pe32nativefile',b'PE32_NATIVE_LARGE_FILE_OK',timeout=180)
                                command('pe32diskprobe run',b'PE32_DISK_DEMAND_EXECUTION_OK',timeout=180)
                                command('pe32persist read',b'PE32_PERSIST_REMOUNT_OK',timeout=180)
                                command('regliveprobe regprobe; read',b'LIVE_REGISTRY_REOPEN_OK')
                                command('check',b'HI5FS_CHECK_OK')
                            elif args.storage_phase=='archive-reopen':
                                command('check',b'HI5FS_CHECK_OK')
                                command('open /users/local/documents/archive-test.txt.zip',b'HI5ARCHIVE_OPEN_OK')
                                fresh_key('ctrl-o',b'HI5FS_EXPLORER')
                                command('open /users/local/documents/archive-test.txt.tar',b'HI5ARCHIVE_OPEN_OK')
                                fresh_key('ctrl-o',b'HI5FS_EXPLORER')
                                command('check',b'HI5FS_CHECK_OK')
                            elif args.storage_phase=='create':
                                command('init',b'HI5FS_MOUNTED')
                                command('volume',b'HI5FS_VOLUME_VERSION=0x0000000000000002')
                                command('mkpattern documents/sample.bin; 33554449',b'HI5FS_TRANSACTION_OK')
                                command('find sample.bin',b'DESKTOP2_FILE_SEARCH_COUNT=0x0000000000000001')
                                command('select documents/sample.bin',b'DESKTOP2_FILE_SELECTED')
                                fresh_key('ctrl-c',b'DESKTOP2_FILE_CLIPBOARD')
                                command('paste documents/temp.bin',b'DESKTOP2_FILE_PASTE_OK')
                                command('select documents/temp.bin',b'DESKTOP2_FILE_SELECTED')
                                fresh_key('ctrl-x',b'DESKTOP2_FILE_CLIPBOARD')
                                command('paste documents/temp2.bin',b'DESKTOP2_FILE_PASTE_OK')
                                command('delete documents/temp2.bin',b'DESKTOP2_DELETE_PENDING')
                                command('confirm',b'HI5FS_TRANSACTION_OK')
                                command('copy documents/sample.bin; documents/copy.bin',b'HI5FS_TRANSACTION_OK')
                                command('check',b'HI5FS_CHECK_OK')
                            elif args.storage_phase=='reopen':
                                command('volume',b'HI5FS_VOLUME_VERSION=0x0000000000000002')
                                command('check',b'HI5FS_CHECK_OK')
                                command('rename documents/copy.bin; moved.bin',b'HI5FS_TRANSACTION_OK')
                                command('check',b'HI5FS_CHECK_OK')
                            else:
                                assert b'HI5FS_RECOVERED' in log.read_bytes(),'Expected fallback to prior valid metadata generation'
                                command('check',b'HI5FS_CHECK_OK')
                            call('screendump',{'filename':str(ROOT/'dist'/f'hi5fs2-{args.storage_phase}.ppm')})
                            call('quit')
                            proc.wait(timeout=10)
                            if proc.returncode!=0:raise RuntimeError('Storage guest exit failed')
                            print(f'PASS: actual AHCI Hi5FS2 {args.storage_phase}',flush=True)
                            return
                        if args.preferred_gop:
                            assert tuple(map(int,shot.read_bytes().split(None,4)[1:3]))==(gw,gh)
                            print(f'Preferred GOP framebuffer readback: {gw}x{gh}',flush=True)
                        for key,marker in [('1',b'GUI_SYSTEM_OPEN'),('2',b'GUI_FILES_OPEN'),('n',b'GUI_FILE_CREATED'),('d',b'GUI_FILE_DELETED'),('3',b'GUI_NETWORK_OPEN'),('m',b'GUI_MENU_TOGGLED'),('t',b'GUI_THEME_DARK'),('4',b'GUI_TERMINAL_OPEN')]:
                            call('human-monitor-command',{'command-line':'sendkey '+key})
                            deadline=time.monotonic()+5
                            while marker not in log.read_bytes() and time.monotonic()<deadline:time.sleep(.1)
                            if marker not in log.read_bytes():raise RuntimeError('GUI input failed: '+key)
                            if key in ('m','t'):
                                time.sleep(.5)
                                call('screendump',{'filename':str(ROOT/'dist'/f'hi5ui-{("launcher" if key=="m" else "dark")}-{args.memory}m.ppm')})
                        for key in ['h','e','l','p','ret']:
                            call('human-monitor-command',{'command-line':'sendkey '+key})
                            time.sleep(.18)
                        deadline=time.monotonic()+8
                        while b'SHELL_HELP_OK' not in log.read_bytes() and time.monotonic()<deadline:time.sleep(.1)
                        if b'SHELL_HELP_OK' not in log.read_bytes():raise RuntimeError('Shell command failed')
                        call('screendump',{'filename':str(ROOT/'dist'/f'terminal-{args.memory}m.ppm')})
                        if args.security_test=='available':
                            def type_command(cmd):
                                for ch in cmd:
                                    key={' ':'spc','=':'equal','(':'shift-9',')':'shift-0',':':'shift-semicolon'}.get(ch,ch)
                                    call('human-monitor-command',{'command-line':'sendkey '+key});time.sleep(.18)
                                call('human-monitor-command',{'command-line':'sendkey ret'});time.sleep(.3)
                            type_command('security')
                            type_command('pehello')
                            if b'SHELL_PEINFO_OK' not in log.read_bytes():raise RuntimeError('PE inventory shell failed')
                            type_command('winconsole')
                            if b'SHELL_WINCONSOLE_OK' not in log.read_bytes():raise RuntimeError('Windows console interactive execution failed')
                            type_command('winruntime')
                            if b'SHELL_WINRUNTIME_OK' not in log.read_bytes():raise RuntimeError('Windows runtime interactive execution failed')
                            type_command('winhello')
                            if b'SHELL_WINHELLO_OK' not in log.read_bytes():raise RuntimeError('Windows fixture interactive execution failed')
                            type_command('set a1 12')
                            type_command('set a2 30')
                            type_command('set b1 =sum(a1:a2)')
                            deadline=time.monotonic()+5
                            while b'SHEET_RESULT=0x000000000000002a' not in log.read_bytes() and time.monotonic()<deadline:time.sleep(.1)
                            if b'SHEET_RESULT=0x000000000000002a' not in log.read_bytes():raise RuntimeError('Hi5Sheet interactive SUM failed')
                            call('human-monitor-command',{'command-line':'sendkey f11'});time.sleep(.3)
                            if b'GUI_SHEET_OPEN' not in log.read_bytes():raise RuntimeError('Hi5Sheet GUI open failed')
                            for key in ['2','0','ret','tab']:
                                call('human-monitor-command',{'command-line':'sendkey '+key});time.sleep(.25)
                            if b'GUI_SHEET_VALUE=0x0000000000000014' not in log.read_bytes():raise RuntimeError('Hi5Sheet GUI cell update failed')
                            call('screendump',{'filename':str(ROOT/'dist'/'sheet-512m.ppm')})
                            call('human-monitor-command',{'command-line':'sendkey esc'});time.sleep(.25)
                            call('human-monitor-command',{'command-line':'sendkey 4'});time.sleep(.25)
                        call('human-monitor-command',{'command-line':'sendkey esc'})
                        time.sleep(.25)
                        call('human-monitor-command',{'command-line':'sendkey 1'})
                        time.sleep(.25)
                        call('human-monitor-command',{'command-line':'sendkey x'})
                        deadline=time.monotonic()+5
                        while b'GUI_MAXIMIZED' not in log.read_bytes() and time.monotonic()<deadline:time.sleep(.1)
                        if b'GUI_MAXIMIZED' not in log.read_bytes():raise RuntimeError('Maximise failed')
                        call('screendump',{'filename':str(ROOT/'dist'/f'settings-{args.memory}m.ppm')})
                        if args.memory==512 and not args.storage_phase:
                            def runtime_key(key,marker):
                                prior=len(log.read_bytes())
                                call('human-monitor-command',{'command-line':'sendkey '+key})
                                deadline=time.monotonic()+10
                                while time.monotonic()<deadline:
                                    if marker in log.read_bytes()[prior:]:return
                                    time.sleep(.1)
                                raise RuntimeError(f'Runtime UI missing {marker!r}')
                            runtime_key('f5',b'GUI_NOTEPAD_OPEN')
                            for k in ['ctrl-x','a','b','c']:
                                call('human-monitor-command',{'command-line':'sendkey '+k});time.sleep(.2)
                            runtime_key('ctrl-x',b'DESKTOP2_NOTE_CUT_OK')
                            runtime_key('ctrl-shift-w',b'GUI_WORD_OPEN')
                            time.sleep(.2)
                            call('human-monitor-command',{'command-line':'sendkey ctrl-a'});time.sleep(.2)
                            runtime_key('ctrl-v',b'DESKTOP2_WORD_PASTE_BYTES=0x0000000000000003')
                            call('human-monitor-command',{'command-line':'sendkey ctrl-a'});time.sleep(.2)
                            runtime_key('ctrl-c',b'DESKTOP2_WORD_COPY_BYTES=0x0000000000000003')
                            runtime_key('esc',b'GUI_HOME')
                            runtime_key('f5',b'GUI_NOTEPAD_OPEN')
                            runtime_key('ctrl-v',b'DESKTOP2_NOTE_PASTE_BYTES=0x0000000000000003')
                            runtime_key('ctrl-x',b'DESKTOP2_NOTE_CUT_OK')
                            print('PASS: Desktop 2 live bidirectional text clipboard',flush=True)
                            runtime_key('ctrl-shift-esc',b'GUI_TASKMANAGER_OPEN')
                            runtime_key('c',b'NATIVE_PROCESS_CREATED=')
                            for _ in range(3):runtime_key('t',b'NATIVE_THREAD_CREATED')
                            runtime_key('s',b'NATIVE_SUSPENDED')
                            runtime_key('r',b'NATIVE_RESUMED')
                            call('screendump',{'filename':str(ROOT/'dist'/'hi5runtime2-threads.ppm')})
                            runtime_key('k',b'NATIVE_TERMINATED')
                            runtime_key('f',b'NATIVE_PROCESS_CREATED=')
                            time.sleep(.6)
                            runtime_key('z',b'RUNTIME2_REAPED=0x0000000000000001')
                            runtime_key('b',b'RUNTIME2_SERVICE_LAUNCHED')
                            runtime_key('esc',b'GUI_HOME')
                            runtime_key('1',b'GUI_SYSTEM_OPEN')
                            prior=len(log.read_bytes())
                            deadline=time.monotonic()+10
                            while b'RUNTIME2_SERVICE_HEARTBEAT_PID=' not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.05)
                            if b'RUNTIME2_SERVICE_HEARTBEAT_PID=' not in log.read_bytes()[prior:]:raise RuntimeError('Service stopped while Settings foreground')
                            runtime_key('ctrl-shift-esc',b'GUI_TASKMANAGER_OPEN')
                            runtime_key('k',b'NATIVE_TERMINATED')
                            call('human-monitor-command',{'command-line':'sendkey esc'})
                            time.sleep(.2)
                            call('human-monitor-command',{'command-line':'sendkey 1'})
                            print('PASS: Runtime 2 Task Manager process/thread/service controls',flush=True)
                        if args.display_test:
                            for key,w,h in [('ctrl-1',640,480),('ctrl-2',800,600),('ctrl-3',1024,768),('ctrl-4',1280,720),('ctrl-5',1600,900),('ctrl-6',1920,1080),('ctrl-2',800,600)]:
                                prior=len(log.read_bytes())
                                call('human-monitor-command',{'command-line':'sendkey '+key})
                                deadline=time.monotonic()+10
                                while b'GRAPHICS_MODE_OK' not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.1)
                                tail=log.read_bytes()[prior:]
                                assert b'GRAPHICS_MODE_OK' in tail and f'GRAPHICS_WIDTH=0x{w:016x}'.encode() in tail and f'GRAPHICS_HEIGHT=0x{h:016x}'.encode() in tail,tail
                                shot=ROOT/'dist'/f'display-{w}x{h}.ppm'
                                call('screendump',{'filename':str(shot)})
                                header=shot.read_bytes().split(None,4)
                                assert header[:3]==[b'P6',str(w).encode(),str(h).encode()],header[:3]
                                print(f'GRAPHICS MODE {w}x{h}: PASS (hardware readback and QMP screenshot)',flush=True)
                    time.sleep(1)
                    if proc.poll() is not None: raise RuntimeError('QEMU exited after kernel-ready marker')
                    evidence=log.read_bytes()
                    validate(evidence)
                    heap,free=validate_heap(evidence,args.memory)
                    try: validate_high_memory_js(evidence,heap)
                    except ValueError:
                        print(evidence.decode('utf-8','replace')[-8000:],flush=True)
                        raise
                    print(f"PASS: adaptive heap {heap//1048576} MiB, {free//256} MiB free conventional frames",flush=True)
                    print(log.read_text(errors='replace'))
                    print(f'PASS: {args.memory} MiB UEFI post-handoff boot')
                    return 0
                if proc.poll() is not None: raise RuntimeError(f'QEMU exited: {proc.returncode}')
                if b'H5K: PANIC' in data or b'H5K: EFI_STATUS=' in data or b'H5K: FAIL ' in data: raise RuntimeError('Guest reported a boot failure: '+data.decode('utf-8','replace')[-4000:])
                time.sleep(.2)
            raise RuntimeError('Timed out waiting for kernel-ready marker')
        finally:
            if args.capture_failure and proc.poll() is None:
                # Capture the current real framebuffer even if a qualification gate failed.
                # Never replace the original exception with a screenshot transport error.
                try:
                    with socket.socket(socket.AF_UNIX) as shot_sock:
                        shot_sock.settimeout(3)
                        shot_sock.connect(qmp)
                        shot_stream=shot_sock.makefile('rwb')
                        json.loads(shot_stream.readline())
                        def shot_call(name, arguments=None):
                            shot_stream.write((json.dumps({'execute':name, **({'arguments':arguments} if arguments else {})})+'\n').encode())
                            shot_stream.flush()
                            while True:
                                reply=json.loads(shot_stream.readline())
                                if 'error' in reply:raise RuntimeError(reply['error'])
                                if 'return' in reply:return reply['return']
                        shot_call('qmp_capabilities')
                        shot_call('screendump',{'filename':str(ROOT/'dist'/f'chrome-direct-final-{args.memory}m.ppm')})
                except Exception as error:
                    print(f'Framebuffer capture unavailable: {error}',flush=True)
            if proc.poll() is None:
                proc.terminate()
                try: proc.wait(timeout=5)
                except subprocess.TimeoutExpired: proc.kill(); proc.wait()
            if log.exists(): print(f'Boot evidence: {log}')
            if args.cpu_trace and trace.exists():
                output=log.with_suffix('.cpu-trace.txt')
                with trace.open('rb') as f:
                    f.seek(max(0,trace.stat().st_size-192*1024))
                    output.write_bytes(f.read())
                # Retain exception lines at the Chrome fault RIP even if later regressions fill the trace tail.
                if log.exists():
                    targets={int(m,16) for m in re.findall(rb'H5K: CHROME_RAW_RIP=0x([0-9a-fA-F]+)',log.read_bytes()) if int(m,16)!=0}
                    matches=[]
                    if targets:
                        with trace.open('rb') as f:
                            for line in f:
                                if b'IP=' not in line or b'v=' not in line: continue
                                m=re.search(rb'IP=[0-9a-fA-F]+:([0-9a-fA-F]+)',line)
                                if m and int(m.group(1),16) in targets and len(matches)<64: matches.append(line)
                    if matches:
                        evidence=log.with_suffix('.chrome-exception.txt')
                        evidence.write_bytes(b''.join(matches))
                        print('Chrome exception evidence:',evidence)
                        print(evidence.read_text(errors='replace'))
                print('QEMU CPU exception trace tail:',output)
                print(output.read_text(errors='replace')[-6000:])

if __name__ == '__main__': raise SystemExit(main())
