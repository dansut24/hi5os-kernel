import unittest
from smoke import ROOT, REQUIRED, validate, validate_heap, validate_high_memory_js
import tomllib
import re, ipaddress

class MarkerTests(unittest.TestCase):
    def test_system_image_version_names(self):
        ver=tomllib.loads((ROOT/"Cargo.toml").read_text())["package"]["version"]
        expected=f"hi5os-v{ver}.img"
        for path in ("scripts/build.sh","scripts/smoke.py","scripts/persistence.py","scripts/network.py","scripts/routed.py","scripts/offline7zip.py","scripts/archive7zip.py",".github/workflows/kernel.yml"):
            with self.subTest(path=path):
                names=re.findall(r"hi5os-v\d+\.\d+\.\d+\.img",(ROOT/path).read_text())
                self.assertTrue(names)
                self.assertEqual(set(names),{expected})

    def test_gui_shortcut_preserves_notepad_save(self):
        desktop=(ROOT/"src/desktop.rs").read_text()
        archive=(ROOT/"scripts/archive7zip.py").read_text()
        persistence=(ROOT/"scripts/persistence.py").read_text()
        self.assertIn("if key==0x40&&self.ctrl{self.select(App::WinDemo);return;}",desktop)
        self.assertIn("if key==0x40||(self.ctrl&&key==0x1f){self.save_note();return;}",desktop)
        self.assertNotIn("if key==0x40{self.select(App::WinDemo);return;}",desktop)
        self.assertIn('key("ctrl-f6")',archive)
        self.assertIn('key("f6");wait(b"GUI_NOTE_SAVED"',persistence)

    def test_network_fixture_addresses(self):
        network=(ROOT/"scripts/network.py").read_text()
        desktop=(ROOT/"src/desktop.rs").read_text()
        for name,source in [("network",network),("desktop",desktop)]:
            for addr in re.findall(r"(?<![\d.])(?:10|127)\.\d+\.\d+\.\d+(?![\d.])",source):
                with self.subTest(file=name,address=addr):
                    ipaddress.IPv4Address(addr)
        self.assertIn("guestfwd=tcp:10.0.2.200:8080",network)
        self.assertIn("http://10.0.2.2:{server.server_port}/hello.exe",network)
        self.assertIn("http://10.0.2.200:8080/hello.exe",network)
        self.assertIn('b"http://10.0.2.200:8080/hello.exe"',desktop)

    def test_boot_version_matches_cargo(self):
        with (ROOT / "Cargo.toml").open("rb") as f:
            version = tomllib.load(f)["package"]["version"]
        self.assertEqual(REQUIRED[0], ("H5K: BOOT v" + version).encode())
    def test_wrong_boot_version(self):
        with self.assertRaises(ValueError):
            validate(b"\n".join([b"H5K: BOOT v0.0.0", *REQUIRED[1:]]))
    def test_valid(self): validate(b'\r\n'.join(REQUIRED))
    def test_native_runtime_real_boot_order(self):
        # Independent of REQUIRED: this is the order emitted in the
        # retained Build 107 boot evidence, plus Build 115 ELF gate
        # and the Build 265 worker handshake emitted by runtime::self_test.
        native = [
            b'H5K: NATIVE_ELF_MEMORY_OK',
            b'H5K: NATIVE_ELF_ABI_OK',
            b'H5K: HLR_LINUX_SYSCALL_CPL3_OK',
            b'H5K: HLR_ELF_PIE_SHARED_CPL3_OK',
            b'H5K: HLR_MEMORY_THREAD_TLS_CPL3_OK',
            b'H5K: HLR_FILE_FUTEX_CLOCK_CPL3_OK',
            b'H5K: HLR_MUSL_POLICY_OK',
            b'H5K: HLR_GLIBC_POLICY_OK',
            b'H5K: HI5SCRIPT_WORKER_WIRE_CPL3_OK',
            b'H5K: HI5SCRIPT_WORKER_EXEC_CPL3_OK',
            b'H5K: HI5SCRIPT_WORKER_SCALAR_CPL3_OK',
            b'H5K: HI5SCRIPT_WORKER_DOM_CPL3_OK',
            b'H5K: HI5SCRIPT_WORKER_SESSION_CPL3_OK',
            b'H5K: NATIVE_PREEMPTION_OK',
            b'H5K: NATIVE_ADDRESS_SPACE_OK',
            b'H5K: NATIVE_IPC_OK',
            b'H5K: NATIVE_FAULT_ISOLATION_OK',
            b'H5K: NATIVE_FILE_HANDLE_OK',
            b'H5K: NATIVE_THREAD_LIFECYCLE_OK',
            b'H5K: NATIVE_RUNTIME_OK',
        ]
        prefix = REQUIRED[:REQUIRED.index(b'H5K: TIMER_IRQ_OK')+1]
        suffix = REQUIRED[REQUIRED.index(b'H5K: NET_FORMAT_TEST_OK'):]
        validate(b'\r\n'.join(prefix + native + suffix))
        # Overall success must not precede its individual qualification gates.
        with self.assertRaises(ValueError):
            validate(b'\r\n'.join(prefix + [native[-1]] + native[:-1] + suffix))
        # Worker handshake must precede native runtime completion gates.
        wrong = native.copy()
        wire=wrong.index(b'H5K: HI5SCRIPT_WORKER_WIRE_CPL3_OK')
        wrong[wire], wrong[wire+1] = wrong[wire+1], wrong[wire]
        with self.assertRaises(ValueError):
            validate(b'\r\n'.join(prefix + wrong + suffix))
        # Every runtime gate is mandatory; a generic success is insufficient.
        for missing in native:
            with self.subTest(missing=missing):
                with self.assertRaises(ValueError):
                    validate(b'\r\n'.join(prefix + [m for m in native if m != missing] + suffix))
    def test_musl_entropy_policy(self):
        data=b'\n'.join(REQUIRED)
        for mode,marker in ((b'H5K: ENTROPY_RDRAND',b'H5K: HLR_MUSL_CPL3_OK\nH5K: HLR_MUSL_FILEMAP_EVENT_CPL3_OK\nH5K: HLR_GLIBC_STATIC_PIE_CPL3_OK'),(b'H5K: ENTROPY_UNAVAILABLE',b'H5K: HLR_MUSL_ENTROPY_BLOCKED\nH5K: HLR_GLIBC_ENTROPY_BLOCKED')):
            with self.assertRaises(ValueError): validate(data+b'\n'+mode)
            validate(data+b'\n'+mode+b'\n'+marker)
    def test_missing_handoff(self):
        with self.assertRaises(ValueError): validate(b'\n'.join(m for m in REQUIRED if m != b'H5K: EXIT_BOOT_SERVICES_OK'))
    def test_wrong_order(self):
        with self.assertRaises(ValueError): validate(b'\n'.join(reversed(REQUIRED)))
    def test_missing_memory_test(self):
        with self.assertRaises(ValueError): validate(b'\n'.join(m for m in REQUIRED if m != b'H5K: FRAME_RW_REUSE_OK'))
    def test_kernel_failure(self):
        with self.assertRaises(ValueError): validate(b'\n'.join(REQUIRED)+b'\nH5K: FAIL STACK_CHECK')
    def test_missing_desktop(self):
        with self.assertRaises(ValueError): validate(b'\n'.join(m for m in REQUIRED if m != b'H5K: DESKTOP_READY'))
    def test_panic(self):
        with self.assertRaises(ValueError): validate(b'\n'.join(REQUIRED)+b'\nH5K: PANIC')
    def test_firmware_failure(self):
        with self.assertRaises(ValueError): validate(b'\n'.join(REQUIRED)+b'\nH5K: EFI_STATUS=')

class HeapEvidenceTests(unittest.TestCase):
    @staticmethod
    def evidence(managed, heap, target=None, free=None):
        mib=1024*1024
        values={"MANAGED_PAGES":managed,"HEAP_RUNTIME_BYTES":heap*mib,
                "HEAP_TARGET_BYTES":(heap if target is None else target)*mib,
                "HEAP_FREE_FRAME_PAGES":managed-heap*256 if free is None else free}
        return b"\\r\\n".join(f"H5K: {key}=0x{val:016x}".encode() for key,val in values.items())
    def test_adaptive_heap_tiers(self):
        for ram,pages,heap in [(256,0x4534,32),(512,0x14534,128),(1024,0x34534,256),(2048,0x74534,768),(4096,0xc0000,1024)]:
            with self.subTest(ram=ram):
                self.assertEqual(validate_heap(self.evidence(pages,heap),ram),(heap*1048576,pages-heap*256))
    def test_missing_metric(self):
        with self.assertRaises(ValueError): validate_heap(b"H5K: MANAGED_PAGES=0x4534",256)
    def test_invalid_tier(self):
        with self.assertRaises(ValueError): validate_heap(self.evidence(0x14534,100),512)
    def test_below_minimum(self):
        for ram,pages,heap in [(512,0x14534,96),(1024,0x34534,192),(2048,0x74534,256),(4096,0xc0000,768)]:
            with self.subTest(ram=ram):
                with self.assertRaises(ValueError): validate_heap(self.evidence(pages,heap),ram)
    def test_over_target(self):
        with self.assertRaises(ValueError): validate_heap(self.evidence(0x14534,128,target=96),512)
    def test_invalid_free_accounting(self):
        with self.assertRaises(ValueError): validate_heap(self.evidence(0x14534,128,free=0x14534),512)
    def test_small_memory_fallback(self):
        self.assertEqual(validate_heap(self.evidence(0x4534,32,target=40),256)[0],32*1048576)

class HighMemoryJsTests(unittest.TestCase):
    markers=[b'H5K: WEB_CORE_HIGH_IMAGE_TEST_COUNT=0x0000000000000040',b'H5K: WEB_CORE_JS_HIGH_MEMORY_BEGIN',b'H5K: WEB_CORE_JS_TEST_ALLOC_BYTES=0x0000000002000000',b'H5K: WEB_CORE_JS_HIGH_MEMORY_OK',b'H5K: KERNEL_READY']
    def test_actual_allocation_required(self):
        validate_high_memory_js(b'\n'.join(self.markers),512*1048576)
        for marker in self.markers:
            with self.subTest(marker=marker):
                with self.assertRaises(ValueError):
                    validate_high_memory_js(b'\n'.join(m for m in self.markers if m!=marker),512*1048576)
    def test_marker_order_required(self):
        with self.assertRaises(ValueError):
            validate_high_memory_js(b'\n'.join(reversed(self.markers)).replace(b'0000000000000040',b'0000000000000080'),1024*1048576)
    def test_low_memory_not_required(self):
        validate_high_memory_js(b'H5K: KERNEL_READY',256*1048576)
    def test_high_memory_boot_invokes_selftest(self):
        source=(ROOT/'src/desktop.rs').read_text()
        start=source.index('H5K: WEB_CORE_JS_HIGH_MEMORY_BEGIN')
        end=source.index('H5K: WEB_CORE_JS_HIGH_MEMORY_OK',start)
        self.assertIn('crate::webjs::self_test()',source[start:end])
        self.assertIn('crate::kernel::halt()',source[start:end])
        self.assertLess(end,source.index('H5K: KERNEL_READY',end))

if __name__ == '__main__': unittest.main()
