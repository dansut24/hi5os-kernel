#!/usr/bin/env python3
"""Hash-pinned, metadata-only package analysis in disposable CI scratch.
No Windows application execution, no release promotion or publisher trust claim."""
import hashlib,json,pathlib,re,subprocess,sys,urllib.parse,urllib.request,resource,csv,io,os,stat
import pefile
from uc_release_catalogue import APPS,ACTIVE_APPS,DEFERRED_APPS,safe_url
from uc_dependency_delta import collect,compare
MAX_DOWNLOAD=512*1024**2
MAX_EXPANDED=2*1024**3
MAX_FILES=100000 # Large office suites include many locale and help files
CHROME_URL="https://dl.google.com/dl/chrome/install/googlechromestandaloneenterprise64.msi"
CHROME_EMBEDDED_PIN="cf56f362007a61886934db6569d3b96b20a8147256dad5c8d79cadd77b621f0f"
# Reviewed direct mirror roots, not a wildcard redirect allowlist.
# Build a deterministic URL for the exact catalogue-selected release and
# require the full catalogue SHA256 before any extraction.
MIRRORS={
    "libreoffice":{
        "ftp.osuosl.org":"/pub/tdf/libreoffice/",
        "mirror.fcix.net":"/tdf/libreoffice/",
        "mirrors.iu13.net":"/tdf/libreoffice/"},
    "vlc":{
        "mirror.lstn.net":"/videolan/vlc/",
        "videolan.mirror.wearetriple.com":"/vlc/",
        "veronanetworks.mm.fcix.net":"/videolan-ftp/vlc/",
        "mirror.fcix.net":"/videolan-ftp/vlc/"}}
def mirror_suffix(app,url):
    path=urllib.parse.unquote(urllib.parse.urlsplit(url).path)
    if app=="libreoffice":
        prefix="/libreoffice/"
        if not path.startswith(prefix):raise ValueError("Unsupported LibreOffice catalogue path")
        suffix=path[len(prefix):]
        if not re.fullmatch(r"stable/\d+\.\d+\.\d+/win/x86_64/LibreOffice_\d+\.\d+\.\d+_Win_x86-64\.msi",suffix):
            raise ValueError("Unsupported LibreOffice release path")
        return suffix
    if app=="vlc":
        prefix="/pub/videolan/vlc/"
        if not path.startswith(prefix):raise ValueError("Unsupported VLC catalogue path")
        suffix=path[len(prefix):]
        if not re.fullmatch(r"\d+\.\d+\.\d+/win64/vlc-\d+\.\d+\.\d+-win64\.exe",suffix):
            raise ValueError("Unsupported VLC release path")
        return suffix
    return None
def candidate_routes(app,url):
    if not safe_url(app,url,APPS[app][1]):raise ValueError("Invalid installer source")
    suffix=mirror_suffix(app,url)
    if suffix is None:return [url]
    return ["https://"+host+root+suffix for host,root in MIRRORS[app].items()]+[url]
def digest(p):
    h=hashlib.sha256()
    with p.open("rb") as f:
        for b in iter(lambda:f.read(1024*1024),b""):h.update(b)
    return h.hexdigest()
class Redirect(urllib.request.HTTPRedirectHandler):
    def __init__(self,app,filename,suffix):self.app=app;self.filename=filename;self.suffix=suffix
    def redirect_request(self,req,fp,code,msg,headers,newurl):
        u=urllib.parse.urlsplit(newurl)
        allowed=set(APPS[self.app][2])
        if self.app in {"powershell","7zip"}:allowed.update({"release-assets.githubusercontent.com","objects.githubusercontent.com"})
        if self.app=="chrome":allowed.update({"dl.google.com","redirector.gvt1.com"})
        mirrors=MIRRORS.get(self.app,{})
        if u.hostname in mirrors:
            path=urllib.parse.unquote(u.path)
            if self.suffix is None or path!=mirrors[u.hostname]+self.suffix or path.rsplit("/",1)[-1]!=self.filename or not safe_name(path.lstrip("/")):
                raise ValueError("Unapproved mirror path")
            allowed.add(u.hostname)
        if u.scheme!="https" or u.hostname not in allowed or u.username or u.password or u.port not in (None,443):
            raise ValueError("Unapproved redirect origin: "+str(u.hostname))
        return super().redirect_request(req,fp,code,msg,headers,newurl)
def fetch_one(app,url,route,expected,dest):
    if expected is None and app!="chrome":raise ValueError("Expected package digest required")
    if expected is not None and not re.fullmatch("[0-9a-f]{64}",expected):raise ValueError("Invalid package digest")
    opener=urllib.request.build_opener(urllib.request.ProxyHandler({}),Redirect(app,urllib.parse.urlsplit(url).path.rsplit("/",1)[-1],mirror_suffix(app,url)))
    h=hashlib.sha256();size=0
    with opener.open(urllib.request.Request(route,headers={"User-Agent":"Hi5OS-UC-inventory"}),timeout=45) as r,dest.open("wb") as out:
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
def fetch(app,url,expected,dest):
    errors=[]
    for route in candidate_routes(app,url):
        try:
            actual=fetch_one(app,url,route,expected,dest)
            print("UC_PACKAGE_ROUTE_OK",app,urllib.parse.urlsplit(route).hostname,flush=True)
            return actual
        except Exception as e:
            dest.unlink(missing_ok=True)
            message=urllib.parse.urlsplit(route).hostname+": "+str(e)[:220]
            errors.append(message)
            print("UC_PACKAGE_ROUTE_RETRY",app,message,flush=True)
    raise ValueError("All reviewed routes failed: "+"; ".join(errors))
def route_self_test():
    lo="https://download.documentfoundation.org/libreoffice/stable/26.8.3/win/x86_64/LibreOffice_26.8.3_Win_x86-64.msi"
    vlc="https://download.videolan.org/pub/videolan/vlc/3.0.24/win64/vlc-3.0.24-win64.exe"
    assert candidate_routes("libreoffice",lo)[1]=="https://mirror.fcix.net/tdf/libreoffice/stable/26.8.3/win/x86_64/LibreOffice_26.8.3_Win_x86-64.msi"
    assert candidate_routes("vlc",vlc)[0]=="https://mirror.lstn.net/videolan/vlc/3.0.24/win64/vlc-3.0.24-win64.exe"
    assert candidate_routes("chrome",CHROME_URL)==[CHROME_URL]
    for bad in [lo.replace("x86_64","../x86_64"),vlc.replace("/3.0.24/","/3.0.24/%2e%2e/")]:
        try:candidate_routes("libreoffice" if "LibreOffice" in bad else "vlc",bad)
        except ValueError:pass
        else:raise AssertionError("Malformed release path accepted")
    print("UC_MIRROR_ROUTE_FIXTURES_OK")
def safe_name(name):
    parts=name.replace("\\","/").split("/")
    return bool(name) and all(p not in {"",".",".."} and ":" not in p and not any(ord(c)<32 for c in p) for p in parts)
def run(*args):
    return subprocess.run(list(map(str,args)),check=True,capture_output=True,text=True,timeout=300).stdout
def validate_msi_names(listing):
    names=[s for s in listing.splitlines() if s.strip()]
    if not names:raise ValueError("MSI file list empty")
    if len(names)>MAX_FILES:raise ValueError(f"MSI file count {len(names)} exceeds {MAX_FILES}")
    normalized=[]
    for name in names:
        # GLib path construction may leave benign current-directory components.
        # Never accept parent traversal, absolute paths or Windows drive/ADS syntax.
        parts=name.replace("\\","/").split("/")
        if not name or name.startswith(("/","\\")) or any(not x or x==".." or ":" in x or any(ord(c)<32 for c in x) for x in parts):
            raise ValueError("Unsafe MSI path "+repr(name)[:240])
        clean="/".join(x for x in parts if x!=".")
        if not clean or not safe_name(clean):raise ValueError("Unsafe normalized MSI path "+repr(name)[:240])
        normalized.append(clean)
    return normalized
def msi_declared_sizes(table):
    rows=list(csv.reader(io.StringIO(table),delimiter="\t",quoting=csv.QUOTE_NONE))
    if len(rows)<4 or "FileSize" not in rows[0]:raise ValueError("MSI File table schema")
    ix=rows[0].index("FileSize")
    total=0
    if len(rows)-3>MAX_FILES:raise ValueError("MSI File table row limit")
    for row in rows[3:]:
        if len(row)!=len(rows[0]) or not re.fullmatch(r"\d+",row[ix]):raise ValueError("Invalid MSI FileSize")
        total+=int(row[ix])
        if total>MAX_EXPANDED:raise ValueError("MSI declared expanded size limit")
    return len(rows)-3,total
def validate_archive_listing(listing,allow_unknown=False):
    names=[];size=0;unknown=0
    for record in re.split(r"\r?\n\r?\n",listing.strip()):
        fields=dict(s.split(" = ",1) for s in record.splitlines() if " = " in s)
        if "Path" not in fields:continue
        name=fields["Path"]
        if not safe_name(name) or fields.get("Symbolic Link") or fields.get("Hard Link") or fields.get("Encrypted","-") not in {"-",""} or fields.get("Attributes","").startswith("l"):
            raise ValueError("Unsafe archive member "+repr(name)[:240])
        names.append(name)
        value=fields.get("Size","").strip()
        if value=="":
            if not allow_unknown and fields.get("Folder")!="+":raise ValueError("Archive size missing: "+repr(name)[:240])
            unknown+=1
        elif re.fullmatch(r"\d+",value):
            size+=int(value)
        else:raise ValueError("Invalid archive member size "+repr(value)[:100])
        if size>MAX_EXPANDED or len(names)>MAX_FILES:raise ValueError("Archive geometry exceeds limit")
    if not names or len(set(n.replace("\\","/").casefold() for n in names))!=len(names):
        raise ValueError("Archive empty or duplicate paths")
    return names,size,unknown
def bounded_run(*args):
    def limits():
        resource.setrlimit(resource.RLIMIT_FSIZE,(MAX_EXPANDED,MAX_EXPANDED))
        resource.setrlimit(resource.RLIMIT_CORE,(0,0))
    r=subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=300,preexec_fn=limits)
    if r.returncode:raise ValueError("Extractor failed: "+str(r.returncode)+" "+r.stderr[-600:]+" "+r.stdout[-600:])
    return r.stdout
def extract(src,root):
    root.mkdir()
    if src.suffix==".msi":
        names=validate_msi_names(run("msiextract","-l",src))
        count,total=msi_declared_sizes(run("msiinfo","export",src,"File"))
        if count!=len(names):raise ValueError(f"MSI list/table count mismatch: {len(names)} vs {count}")
        print("UC_MSI_PREFLIGHT_OK",src.name,count,"files",total,"declared bytes",flush=True)
        # MSI cabinet extraction never executes custom actions.
        bounded_run("msiextract","-C",root,src)
    else:
        listing=run("7z","l","-slt","-ba",src)
        # NSIS solid compression does not always expose individual file sizes.
        # Accept unknown sizes only for a positively identified NSIS container.
        header=run("7z","l","-slt",src).split("----------",1)[0]
        nsis=bool(re.search(r"(?m)^Type = Nsis\s*$",header))
        names,size,unknown=validate_archive_listing(listing,nsis)
        print("UC_ARCHIVE_PREFLIGHT_OK",src.name,len(names),"members",size,"known bytes",unknown,"unknown sizes",flush=True)
        if unknown and not nsis:raise ValueError("Unknown sizes require NSIS")
        bounded_run("7z","x","-y",f"-o{root}",src)
    files=[];total=0
    for p in root.rglob("*"):
        info=p.lstat()
        if not p.resolve().is_relative_to(root.resolve()) or not (stat.S_ISDIR(info.st_mode) or stat.S_ISREG(info.st_mode)):
            raise ValueError("Unsafe extraction result "+repr(str(p))[:240])
        if stat.S_ISREG(info.st_mode):
            if info.st_nlink!=1:raise ValueError("Unexpected extracted hard link")
            total+=info.st_size;files.append(p)
            if total>MAX_EXPANDED or len(files)>MAX_FILES:raise ValueError("Expanded package limit")
    if not files:raise ValueError("No files extracted")
    print("UC_EXTRACTED_GEOMETRY_OK",src.name,len(files),total,flush=True)
    return files
def extraction_self_test():
    assert validate_msi_names("Program Files/./LibreOffice/program/soffice.exe\n") == ["Program Files/LibreOffice/program/soffice.exe"]
    for bad in ["/etc/passwd","a/../b","C:/x","a//b"]:
        try:validate_msi_names(bad)
        except ValueError:pass
        else:raise AssertionError("Unsafe MSI member accepted")
    table="File\tFileSize\r\ns72\ti4\r\nFile\tFile\r\nf1\t123\r\nf2\t456\r\n"
    assert msi_declared_sizes(table)==(2,579)
    nsis="Path = vlc.exe\nSize = \n\nPath = libvlc.dll\nSize = 123\n"
    assert validate_archive_listing(nsis,True)==(["vlc.exe","libvlc.dll"],123,1)
    for listing,unknown in [(nsis,False),("Path = ../escape\nSize = \n",True),("Path = a\nSize = -1\n",True)]:
        try:validate_archive_listing(listing,unknown)
        except ValueError:pass
        else:raise AssertionError("Unsafe archive listing accepted")
    print("UC_EXTRACTION_FIXTURES_OK")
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
    cat=json.loads(catalogue.read_text())
    candidates=cat["apps"]
    if set(candidates)!=set(ACTIVE_APPS) or cat.get("active_apps")!=list(ACTIVE_APPS):raise ValueError("Active catalogue scope mismatch")
    work.mkdir(parents=True,exist_ok=True);dist.mkdir(parents=True,exist_ok=True)
    summary={"mode":"CI static inspection only; publisher verification and guest qualification pending","apps":{}}
    summary["active_apps"]=list(ACTIVE_APPS)
    summary["deferred_apps"]=list(DEFERRED_APPS)
    good=[]
    required={"libreoffice":{"soffice.exe","soffice.bin"},"vlc":{"vlc.exe"},"powershell":{"pwsh.exe"},"7zip":{"7zfm.exe","7z.exe"}}
    for app in ACTIVE_APPS:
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
                root=pathlib.Path(os.environ.get("UC_EXTRACT_ROOT",str(work)))/(app+"-payload");files=extract(src,root);modules={}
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
        if app!="chrome" and os.environ.get("UC_EXTRACT_ROOT"):
            import shutil
            shutil.rmtree(pathlib.Path(os.environ["UC_EXTRACT_ROOT"])/(app+"-payload"),ignore_errors=True)
    merged=compare({},collect(good))
    merged["scope"]="static dependency inventory, architecture and delay status preserved"
    (dist/"uc-combined-dependencies.json").write_text(json.dumps(merged,indent=2))
    print("UC_COMBINED_INVENTORY",len(good),"apps",merged["total_unique"],"unique",len(merged["shared"]),"shared",flush=True)
    assert {app for app,_ in good}==set(ACTIVE_APPS),"Incomplete active inventory; no qualification or update approval"
    print("UC_CORE_THREE_INVENTORY_OK",flush=True)
if __name__=="__main__":
    route_self_test()
    extraction_self_test()
    if len(sys.argv)>1:main(*map(pathlib.Path,sys.argv[1:4]))
