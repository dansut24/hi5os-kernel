#!/usr/bin/env python3
"""Correlate a contained guest fault with hash-pinned original PE bytes."""
import json
import re
import sys
from pathlib import Path
import hashlib
import pefile
from capstone import Cs, CS_ARCH_X86, CS_MODE_64

log, launcher, companion, output = map(Path, sys.argv[1:])
text = log.read_text(errors="replace")
def values(name):
    return re.findall(r"H5K: " + re.escape(name) + r"=(0x[0-9a-fA-F]+)", text)
def last(name):
    a = values(name)
    return int(a[-1], 16) if a else None
rip = last("CHROME64_SHARED_NATIVE_RIP")
fault = last("CHROME64_SHARED_NATIVE_FAULT")
report = {"shared_status": last("CHROME64_SHARED_STATUS"), "rip": rip, "fault": fault, "prior_fault_reproduced": rip == 0x1058917e4 and fault == 0x10}
if rip is not None:
    assert last("DIRECT_FAULT_CONTEXT_VALID") == 1, "missing CPU fault context"
    base = last("DIRECT_FAULT_MODULE_BASE")
    rva = last("DIRECT_FAULT_RVA")
    assert base is not None and rva is not None and base+rva == rip
    binary = {0x105000000: launcher, 0x105800000: companion}.get(base)
    assert binary is not None, f"unexpected image base {base:#x}"
    registers = dict(re.findall(r"H5K: DIRECT_FAULT_REG\|([A-Z0-9]+)\|(0x[0-9a-fA-F]+)", text))
    assert len(registers) == 16, "incomplete register capture"
    guest = re.findall(r"H5K: DIRECT_FAULT_INSTRUCTION\|([0-9a-f]+)", text)
    assert guest, "missing guest instruction bytes"
    pe = pefile.PE(str(binary), fast_load=True)
    pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_EXCEPTION"]])
    raw = pe.get_data(rva, min(16, len(bytes.fromhex(guest[-1]))))
    cs = Cs(CS_ARCH_X86, CS_MODE_64)
    instructions = list(cs.disasm(bytes.fromhex(guest[-1]), rip, count=1))
    assert instructions, "fault instruction cannot be decoded"
    ins = instructions[0]
    report.update({"module":binary.name,"sha256":hashlib.sha256(binary.read_bytes()).hexdigest(),"rva":rva,"registers":registers,"error_code":last("DIRECT_FAULT_ERROR"),"flags":last("DIRECT_FAULT_FLAGS"),"guest_bytes":guest[-1],"original_bytes":raw.hex(),"fault_instruction":ins.mnemonic+" "+ins.op_str,"stack_words":values("DIRECT_FAULT_STACK")[-16:],"teb_tls":last("DIRECT_FAULT_TEB_TLS"),"teb_peb":last("DIRECT_FAULT_TEB_PEB"),"peb_ldr":last("DIRECT_FAULT_PEB_LDR"),"peb_params":last("DIRECT_FAULT_PEB_PARAMS")})
    for e in getattr(pe,"DIRECTORY_ENTRY_EXCEPTION",[]):
        begin,end=e.struct.BeginAddress,e.struct.EndAddress
        if begin<=rva<end:
            report["runtime_function"]={"begin":begin,"end":end,"unwind":e.struct.UnwindData}
            if rva-begin<=65536:
                data=pe.get_data(begin,min(end-begin,rva-begin+16))
                preceding=[{"address":hex(i.address),"mnemonic":i.mnemonic,"operands":i.op_str} for i in cs.disasm(data,base+begin) if i.address<=rip]
                report["preceding_instructions"]=preceding[-24:]
            break
    report["version_check"]={k.lower():last("DIRECT_VERIFY_"+k) for k in ["TYPES","MASK","RETURN_ADDRESS","SIZE","MAJOR","MINOR","BUILD","PLATFORM","SP_MAJOR","SP_MINOR","RESULT","LAST_ERROR"]}
else:
    report["next_import"]=re.findall(r"H5K: CHROME64_SHARED_FIRST_IMPORT\|([^\r\n]+)",text)
    assert report["shared_status"] in (1,2), "unexpected shared outcome"
output.write_text(json.dumps(report,indent=2)+"\n")
print(json.dumps(report,indent=2))
print("DIRECT28_FAULT_EVIDENCE_OK")
