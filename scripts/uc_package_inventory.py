#!/usr/bin/env python3
"""Hash-pinned, metadata-only package analysis in disposable CI scratch.
No Windows application execution, no release promotion or publisher trust claim."""
import hashlib,json,pathlib,re,subprocess,sys,urllib.parse,urllib.request
import pefile
from uc_release_catalogue import APPS,safe_url
from uc_dependency_delta import collect,compare
MAX_DOWNLOAD=512*1024**2
MAX_EXPANDED=2*1024**3
MAX_FILES=20000
CHROME_URL="https://dl.google.com/dl/chrome/install/googlechromestandaloneenterprise64.msi"
CHROME_EMBEDDED_PIN="cf56f362007a61886934db6569d3b96b20a8147256dad5c8d79cadd77b621f0f"
MIRRORS={"libreoffice":{"ftp.osuosl.org":"/pub/tdf/libreoffice/"},"vlc":{"veronanetworks.mm.fcix.net":"/videolan-ftp/vlc/"}}
def digest(p):
    h=hashlib.sha256()
    with p.open("rb") as f:
        for b in iter(lambda:f.read(1024*1024),b""):h.update(b)
    return h.hexdigest()
class Redirect(urllib.request.HTTPRedirectHandler):
    def __init__(self,app,filename):self.app=app;self.filename=filename
    def redirect_request(self,req,fp,code,msg,headers,newurl):
        u=urllib.parse.urlsplit(newurl)
        allowed=set(APPS[self.app][2])
        if self.app in {"powershell","7zip"}:allowed.update({"release-assets.githubusercontent.com","objects.githubusercontent.com"})
        if self.app=="chrome":allowed.update({"dl.google.com","redirector.gvt1.com"})
        mirrors=MIRRORS.get(self.app,{})
        if u.hostname in mirrors:
            path=urllib.parse.unquote(u.path)
            if not path.startswith(mirrors[u.hostname]) or path.rsplit("/",1)[-1]!=self.filename or not safe_name(path.lstrip("/")):
                raise ValueError("Unapproved mirror path")
            allowed.add(u.hostname)
        if u.scheme!="https" or u.hostname not in allowed or u.username or u.password or u.port not in (None,443):
            raise ValueError("Unapproved redirect origin: "+str(u.hostname))
        return super().redirect_request(req,fp,code,msg,headers,newurl)
def fetch(app,url,expected,dest):
    if not safe_url(app,url,APPS[app][1]):raise ValueError("Invalid installer source")
    if expected is None and app!="chrome":raise ValueError("Expected package digest required")
    if expected is not None and not re.fullmatch("[0-9a-f]{64}",expected):raise ValueError("Invalid package digest")
    opener=urllib.request.build_opener(Redirect(app,urllib.parse.urlsplit(url).path.rsplit("/",1)[-1]))
    h=hashlib.sha256();size=0
    with opener.open(urllib.request.Request(url,headers={"User-Agent":"Hi5OS-UC-inventory"}),timeout=90) as r,dest.open("wb") as out:
        for b in iter(lambda:r.read(1024*1024),b""):
            size+=len(b)
            if size>MAX_DOWNLOAD:raise ValueError("Installer download limit")
            h.update(b);out.write(b)
    actual=h.hexdigest()
    if not size or (expected is not None and actual!=expected):
        raise ValueError("Package digest mismatch: expected "+str(expected)+" observed "+actual)
    if expected is None:
        print("UC_OUTER_MSI_OBSERVED_NOT_AUTHENTICATED",app,size,actual,flush=True)
    else:
        print("UC_PACKAGE_HASH_OK",app,size,expected,flush=True)
    return actual
def safe_name(name):
    parts=name.replace("\\","/").split("/")
    return bool(name) and all(p not in {"",".",".."} and ":" not in p and not any(ord(c)<32 for c in p) for p in parts)
def run(*args):
    return subprocess.run(list(map(str,args)),check=True,capture_output=True,text=True,timeout=300).stdout
def extract(src,root):
    root.mkdir()
    if src.suffix==".msi":
        names=[s.strip() for s in run("msiextract","-l",src).splitlines() if s.strip()]
        if not names or len(names)>MAX_FILES or not all(safe_name(n) for n in names):
            raise ValueError("Unsafe MSI file list")
        # msiextract reads database/cabinets and never executes custom actions.
        run("msiextract","-C",root,src)
    else:
        listing=run("7z","l","-slt","-ba",src)
        names=[];size=0
        for record in re.split(r"\r?\n\r?\n",listing.strip()):
            fields=dict(s.split(" = ",1) for s in record.splitlines() if " = " in s)
            if "Path" not in fields:continue
            name=fields["Path"]
            if not safe_name(name) or fields.get("Symbolic Link") or fields.get("Hard Link") or fields.get("Encrypted","-") not in {"-",""} or fields.get("Attributes","").startswith("l"):
                raise ValueError("Unsafe archive member "+name)
            names.append(name);size+=int(fields.get("Size","0"))
        if not names or len(names)>MAX_FILES or size>MAX_EXPANDED or len(set(n.replace("\\","/").casefold() for n in names))!=len(names):
            raise ValueError("Archive geometry or duplicate names")
        run("7z","x","-y",f"-o{root}",src)
    files=[];total=0
    for p in root.rglob("*"):
        if p.is_symlink() or not p.resolve().is_relative_to(root.resolve()):raise ValueError("Unsafe extraction result")
        if p.is_file():
            total+=p.stat().st_size;files.append(p)
            if total>MAX_EXPANDED or len(files)>MAX_FILES:raise ValueError("Expanded package limit")
    if not files:raise ValueError("No files extracted")
    return files
def pe_inventory(p,rel):
    m=pefile.PE(str(p),fast_load=True)
    try:
        if m.FILE_HEADER.Machine not in (0x14c,0x8664):raise ValueError("Unexpected architecture: "+rel)
        m.parse_data_directories(directories=[1,13])
        imports=[]
        for attr,delay in [("DIRECTORY_ENTRY_IMPORT",False),("DIRECTORY_ENTRY_DELAY_IMPORT",True)]:
            for d in getattr(m,attr,[]):
                for i in d.imports:
                    sym=f"#{i.ordinal}" if i.import_by_ordinal else i.name.decode("ascii")
                    imports.append({"dll":d.dll.decode("ascii").lower(),"symbol":sym,"delay":delay,"iat_rva":i.address-m.OPTIONAL_HEADER.ImageBase})
        return {"machine":hex(m.FILE_HEADER.Machine),"image_bytes":m.OPTIONAL_HEADER.SizeOfImage,"sha256":digest(p),"imports":imports}
    finally:m.close()
def main(catalogue,work,dist):
    candidates=json.loads(catalogue.read_text())["apps"]
    work.mkdir(parents=True,exist_ok=True);dist.mkdir(parents=True,exist_ok=True)
    summary={"mode":"CI static inspection only; publisher verification and guest qualification pending","apps":{}}
    good=[]
    required={"libreoffice":{"soffice.exe","soffice.bin"},"vlc":{"vlc.exe"},"powershell":{"pwsh.exe"},"7zip":{"7zfm.exe","7z.exe"}}
    for app in APPS:
        dest=dist/f"uc-inventory-{app}.json"
        try:
            candidate=candidates[app]
            if candidate["state"]!="discovered_unverified":raise ValueError("Candidate not discovered")
            # Mutable Chrome URL currently differs from WinGet catalogue; preserve
            # separately qualified regression pin, do not mislabel as latest.
            url,expected=(CHROME_URL,None) if app=="chrome" else (candidate["installer_url"],candidate["expected_sha256"])
            src=work/(app+"."+APPS[app][1]);sha=fetch(app,url,expected,src)
            if app=="chrome":
                subprocess.run([sys.executable,"scripts/chrome_direct_extract.py",str(src),str(work/"chrome-payload"),str(dest)],check=True,timeout=480)
                data=json.loads(dest.read_text())
                if data["installer_sha256"]!=CHROME_EMBEDDED_PIN or data["msi_sha256"]!=sha:
                    raise ValueError("Embedded Chrome regression identity mismatch")
                data["qualification_version"]="159.0.8154.59"
                data["embedded_installer_sha256"]=CHROME_EMBEDDED_PIN
                data["catalogue_outer_hash_match"]=sha==candidate["expected_sha256"]
                data["outer_package_authenticated"]=False
                data["hash_scope"]="pinned embedded installer only; outer MSI observed, not pinned or authenticated"
                print("UC_CHROME_EMBEDDED_HASH_OK",CHROME_EMBEDDED_PIN,flush=True)
            else:
                root=work/(app+"-payload");files=extract(src,root);modules={}
                if APPS[app][1]=="exe":modules["$installer"]=pe_inventory(src,"$installer")
                for p in sorted(files):
                    if p.suffix.lower() not in {".exe",".dll",".bin",".pyd"}:continue
                    with p.open("rb") as s:
                        if s.read(2)!=b"MZ":continue
                    rel=p.relative_to(root).as_posix()
                    modules[rel]=pe_inventory(p,rel)
                names={pathlib.PurePosixPath(n).name.lower() for n in modules}
                if not required[app].issubset(names):raise ValueError("Required executable payload missing: "+str(required[app]-names))
                data={"modules":modules,"qualification_version":candidate["version"],"file_count":len(files)}
            data.setdefault("hash_scope","full downloaded package matches catalogue SHA256; not publisher authentication")
            data.update({"app":app,"source_url":url,"package_sha256":sha,"catalogue_version":candidate["version"],"publisher_verified":False,"guest_qualified":False,"deployment_approved":False})
            dest.write_text(json.dumps(data,indent=2))
            count=sum(len(m["imports"]) for m in data["modules"].values())
            summary["apps"][app]={"status":"inventoried","modules":len(data["modules"]),"import_entries":count,"version":data["qualification_version"]}
            good.append((app,dest))
            print("UC_PACKAGE_INVENTORY_OK",app,len(data["modules"]),"modules",count,"imports",flush=True)
        except Exception as e:
            summary["apps"][app]={"status":"blocked","reason":str(e)[:500]}
            print("UC_PACKAGE_INVENTORY_BLOCKED",app,str(e)[:500],flush=True)
        (dist/"uc-inventory-summary.json").write_text(json.dumps(summary,indent=2))
    merged=compare({},collect(good))
    merged["scope"]="static dependency inventory, architecture and delay status preserved"
    (dist/"uc-combined-dependencies.json").write_text(json.dumps(merged,indent=2))
    print("UC_COMBINED_INVENTORY",len(good),"apps",merged["total_unique"],"unique",len(merged["shared"]),"shared",flush=True)
    assert len(good)==len(APPS),"Incomplete inventory; no qualification or update approval"
if __name__=="__main__":
    main(*map(pathlib.Path,sys.argv[1:4]))
