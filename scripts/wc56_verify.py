"""Independent Chrome MSI inventory and streamed guest disk verification."""
import csv, hashlib, json, pathlib, re, struct, sys, zlib
mode=sys.argv[1]
if mode=="host":
    import olefile
    msi=pathlib.Path(sys.argv[2]);out=pathlib.Path(sys.argv[3])
    alphabet="0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz._"
    def decode(s):
        result=""
        for c in s:
            v=ord(c)
            if 0x3800<=v<0x4800:result+=alphabet[(v-0x3800)&63]+alphabet[(v-0x3800)>>6]
            elif 0x4800<=v<0x4840:result+=alphabet[v-0x4800]
            else:result+=c
        return result
    streams={}
    wanted={"Binary.GoogleChromeInstaller":"chrome-bootstrap.exe","Binary.MsiInstallerCustomActionDll":"chrome-action.dll"}
    with olefile.OleFileIO(str(msi)) as o:
        for n in o.listdir(streams=True,storages=False):
            name=decode(n[-1])
            if name not in wanted:continue
            with o.openstream(n) as f:
                h=hashlib.sha256();size=0
                for b in iter(lambda:f.read(65536),b""):h.update(b);size+=len(b)
            assert size==o.get_size(n)
            streams[wanted[name]]={"sha256":h.hexdigest(),"size":size}
    assert len(streams)==2,streams
    def table(name):
        with (out/f"chrome-table-{name}.txt").open(newline="") as f:
            rows=list(csv.reader(f,delimiter="\t"))
        return rows[3:]
    manifest={"payloads":streams,"actions":{r[0]:int(r[1]) for r in table("CustomAction")},"sequence":{r[0]:int(r[2]) for r in table("InstallExecuteSequence")}}
    (out/"wc56-expected.json").write_text(json.dumps(manifest,indent=2))
    print("PASS: independent actual MSI custom-action, sequence and binary payload hashes",len(manifest["actions"]),len(manifest["sequence"]),streams)
else:
    p=pathlib.Path(sys.argv[2]);out=pathlib.Path(sys.argv[3]);phase=sys.argv[4]
    m=json.loads((out/"wc56-expected.json").read_text())
    log=(out/f"hi5compat10-{phase}.log").read_text(errors="replace")
    assert dict((n,int(t)) for n,t in re.findall(r"H5K: WC5_ACTION\|([^|\r\n]+)\|(\d+)",log))==m["actions"]
    assert dict((n,int(t)) for n,t in re.findall(r"H5K: WC5_SEQUENCE\|([^|\r\n]+)\|(-?\d+)",log))==m["sequence"]
    if phase=="chrome":
        assert dict(re.findall(r"H5K: WC6_PAYLOAD\|([^|\r\n]+)\|([0-9a-f]{64})",log))=={k:v["sha256"] for k,v in m["payloads"].items()}
    with p.open("rb") as f:
        banks=[]
        for base in (32769,32786):
            f.seek(base*512);h=f.read(512);raw=f.read(8192)
            if h[:8]!=b"H5FS0001" or zlib.crc32(h[:508])!=struct.unpack_from("<I",h,508)[0]:continue
            ver,gen,nxt,count,checksum,data,end=struct.unpack_from("<7I",h,8)
            assert ver==2 and count<=64 and zlib.crc32(raw)==checksum
            banks.append((gen,raw,count))
        gen,raw,count=max(banks,key=lambda b:b[0])
        entries={}
        for i in range(count):
            e=raw[i*128:(i+1)*128];id,parent=struct.unpack_from("<II",e);entries[id]=(parent,e[8],e[40:40+e[10]].decode("ascii").lower(),*struct.unpack_from("<III",e,12))
        def path(id):
            parts=[]
            while id!=1:
                e=entries[id];parts.append(e[2]);id=e[0]
            return "/"+"/".join(reversed(parts))
        files={path(id):e for id,e in entries.items() if e[1]==2}
        root="/users/local/wincompat/"
        assert root+"chrome/msi-registry.h5r" not in files
        def read(name,expected=None):
            e=files[name];size,start,crc=e[3:];f.seek((32803+start)*512);h=hashlib.sha256();c=0;remain=size;data=bytearray()
            while remain:
                b=f.read(min(65536,remain));assert b
                h.update(b);c=zlib.crc32(b,c);remain-=len(b)
                if expected is None:data.extend(b)
            assert c==crc
            if expected:assert size==expected["size"] and h.hexdigest()==expected["sha256"],name
            return bytes(data)
        for k,v in m["payloads"].items():read(root+"chrome/"+k,v)
        assert read(root+"chrome/chrome-stage.txt").startswith(b"STAGED ONLY - NOT INSTALLED")
        b=read(root+"action/msi-registry.h5r");assert b[:8]==b"H5REG001";n=struct.unpack_from("<H",b,8)[0];pos=10;reg={}
        for i in range(n):
            k,v,ty,l=struct.unpack_from("<BBBH",b,pos);pos+=5;key=b[pos:pos+k].decode();pos+=k;name=b[pos:pos+v].decode();pos+=v;value=b[pos:pos+l];pos+=l;reg[(key,name)]=(ty,value)
        assert pos==len(b) and reg[("hkcu/software/hi5fixture","version")]==(4,struct.pack("<I",42))
        assert reg[("hkcu/software/hi5fixture","label")]==(1,b"wc6-live")
    print("PASS: actual staged binaries byte-exact and isolated action registry persisted; Chrome not installed",phase)
