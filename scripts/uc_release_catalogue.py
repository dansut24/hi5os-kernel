#!/usr/bin/env python3
"""Candidate discovery from an immutable WinGet catalogue revision.
Metadata only: expected SHA256 is not publisher authentication or qualification.
Never downloads or executes installers and never promotes a release."""
import json, os, pathlib, re, sys, urllib.parse, urllib.request
import yaml
APPS={
    "chrome":("Google.Chrome","msi",{"dl.google.com"}),
    "libreoffice":("TheDocumentFoundation.LibreOffice","msi",{"download.documentfoundation.org","downloadarchive.documentfoundation.org"}),
    "vlc":("VideoLAN.VLC","exe",{"download.videolan.org","get.videolan.org"}),
    "powershell":("Microsoft.PowerShell","msi",{"github.com"}),
    "7zip":("7zip.7zip","exe",{"github.com","www.7-zip.org","7-zip.org"}),
}
REPO="microsoft/winget-pkgs"
def version(s):
    if not isinstance(s,str) or not re.fullmatch(r"\d+(?:\.\d+){1,3}",s):return None
    parts=tuple(map(int,s.split(".")))
    return parts+(0,)*(4-len(parts))
def package_path(package):
    return "manifests/"+package[0].lower()+"/"+package.replace(".","/")
def safe_url(app,url,extension):
    u=urllib.parse.urlsplit(url)
    if u.scheme!="https" or u.hostname not in APPS[app][2] or u.username or u.password or u.port not in (None,443) or u.fragment:return False
    if not u.path.lower().endswith("."+extension):return False
    if u.hostname=="github.com":
        prefix="/PowerShell/PowerShell/releases/download/" if app=="powershell" else "/ip7z/7zip/releases/download/"
        if not u.path.lower().startswith(prefix.lower()):return False
    if app=="chrome" and u.path!="/dl/chrome/install/googlechromestandaloneenterprise64.msi":return False
    return True
def select(app,doc,expected_version):
    package,ext,_=APPS[app]
    if doc.get("PackageIdentifier")!=package or str(doc.get("PackageVersion"))!=expected_version:
        raise ValueError("Manifest identity mismatch")
    candidates=set()
    for x in doc.get("Installers",[]):
        if x.get("Architecture",doc.get("Architecture"))!="x64":continue
        url=x.get("InstallerUrl","")
        if not isinstance(url,str) or not safe_url(app,url,ext):continue
        digest=str(x.get("InstallerSha256","")).lower()
        if not re.fullmatch(r"[a-f0-9]{64}",digest) or digest=="0"*64:continue
        candidates.add((url,digest))
    if len(candidates)!=1:raise ValueError(f"Expected one unique allowed x64 {ext} package, found {len(candidates)}")
    url,digest=candidates.pop()
    return {"app":app,"package":package,"version":expected_version,"architecture":"x64","installer_url":url,
            "expected_sha256":digest,"state":"discovered_unverified","publisher_verified":False,"guest_qualified":False,"deployment_approved":False}
def get(url,json_data=False):
    host=urllib.parse.urlsplit(url).hostname
    if host not in {"api.github.com","raw.githubusercontent.com"}:raise ValueError("Catalogue origin")
    headers={"User-Agent":"Hi5OS-UC-catalogue","Accept":"application/vnd.github+json" if json_data else "text/plain"}
    token=os.environ.get("GITHUB_TOKEN")
    if token and host=="api.github.com":headers["Authorization"]="Bearer "+token
    with urllib.request.urlopen(urllib.request.Request(url,headers=headers),timeout=45) as response:
        if urllib.parse.urlsplit(response.geturl()).hostname!=host:raise ValueError("Unexpected catalogue redirect")
        data=response.read(8*1024*1024+1)
    if len(data)>8*1024*1024:raise ValueError("Catalogue response limit")
    return json.loads(data) if json_data else yaml.safe_load(data)
def discover(output):
    head=get(f"https://api.github.com/repos/{REPO}/commits/master",True)["sha"]
    if not re.fullmatch("[0-9a-f]{40}",head):raise ValueError("Invalid catalogue revision")
    result={"catalogue_revision":head,"mode":"candidate metadata only","apps":{}}
    output.parent.mkdir(parents=True,exist_ok=True)
    for app,(package,_,_) in APPS.items():
        try:
            path=package_path(package)
            listing=get(f"https://api.github.com/repos/{REPO}/contents/{path}?ref={head}",True)
            versions=sorted((x["name"] for x in listing if x["type"]=="dir" and version(x["name"]) is not None),key=version,reverse=True)
            if not versions:raise ValueError("No numeric release directory")
            v=versions[0]
            doc=get(f"https://raw.githubusercontent.com/{REPO}/{head}/{path}/{v}/{package}.installer.yaml")
            result["apps"][app]=select(app,doc,v)
            print("UC_RELEASE_DISCOVERED",app,v,flush=True)
        except Exception as e:
            result["apps"][app]={"state":"discovery_blocked","reason":str(e)[:300],"deployment_approved":False}
            print("UC_RELEASE_BLOCKED",app,str(e)[:300],flush=True)
        output.write_text(json.dumps(result,indent=2))
    assert all(x["state"]=="discovered_unverified" for x in result["apps"].values()),"One or more catalogue sources blocked; no release approved"
    print("UC_RELEASE_CATALOGUE_OK")
def self_test():
    def doc(app,url):
        return {"PackageIdentifier":APPS[app][0],"PackageVersion":"1.2.3","Installers":[{"Architecture":"x64","InstallerUrl":url,"InstallerSha256":"a"*64}]}
    a=doc("chrome","https://dl.google.com/dl/chrome/install/googlechromestandaloneenterprise64.msi")
    assert not select("chrome",a,"1.2.3")["deployment_approved"]
    assert version("10.2")>version("9.99") and version("7.7.0-preview") is None
    for url in ["http://dl.google.com/dl/chrome/install/googlechromestandaloneenterprise64.msi","https://dl.google.com.evil.test/x.msi","https://dl.google.com/other.msi"]:
        try:select("chrome",doc("chrome",url),"1.2.3")
        except ValueError:pass
        else:raise AssertionError("Unsafe source accepted")
    assert safe_url("powershell","https://github.com/PowerShell/PowerShell/releases/download/v7.6.1/PowerShell-7.6.1-win-x64.msi","msi")
    assert not safe_url("powershell","https://github.com/other/repo/releases/download/v7/x.msi","msi")
    print("UC_RELEASE_CATALOGUE_FIXTURES_OK")
if __name__=="__main__":
    self_test()
    if len(sys.argv)>1:discover(pathlib.Path(sys.argv[1]))
