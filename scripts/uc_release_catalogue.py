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
    "powershell":("Microsoft.PowerShell","msi",{"github.com","download.microsoft.com"}),
    "7zip":("7zip.7zip","exe",{"github.com","www.7-zip.org","7-zip.org"}),
}
# User-approved active qualification scope. Deferred apps retain their
# source definitions and fixtures but are neither fetched nor required.
ACTIVE_APPS=("chrome","powershell","7zip")
DEFERRED_APPS=("libreoffice","vlc")
REPO="microsoft/winget-pkgs"
# Explicit qualification track, not an automatic fallback or deployment downgrade.
# Revisit the LTS series on vendor lifecycle changes; current MSI support is 7.6.
TRACKS={"powershell":(7,6)}
def track_name(app):return "7.6 LTS MSI" if app=="powershell" else "latest numeric catalogue version"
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
    if app=="powershell" and u.hostname=="download.microsoft.com":
        if not re.fullmatch(r"/download/[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}/PowerShell-\d+\.\d+\.\d+-win-x64\.msi",u.path):return False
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
        if app=="powershell":
            v=version(expected_version)
            if v is None or v[3]!=0:continue
            filename="PowerShell-"+".".join(map(str,v[:3]))+"-win-x64.msi"
            if urllib.parse.urlsplit(url).path.rsplit("/",1)[-1]!=filename:continue
            if urllib.parse.urlsplit(url).hostname=="github.com" and f"/v{v[0]}.{v[1]}.{v[2]}/" not in urllib.parse.urlsplit(url).path:continue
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
    result["active_apps"]=list(ACTIVE_APPS)
    result["deferred_apps"]=list(DEFERRED_APPS)
    for app in ACTIVE_APPS:
        package,_,_=APPS[app]
        try:
            path=package_path(package)
            listing=get(f"https://api.github.com/repos/{REPO}/contents/{path}?ref={head}",True)
            versions=sorted((x["name"] for x in listing if x["type"]=="dir" and version(x["name"]) is not None),key=version,reverse=True)
            if not versions:raise ValueError("No numeric release directory")
            latest=versions[0]
            track=TRACKS.get(app)
            eligible=[v for v in versions if track is None or version(v)[:len(track)]==track]
            if not eligible:raise ValueError("Configured qualification series absent; explicit review required")
            v=eligible[0]
            doc=get(f"https://raw.githubusercontent.com/{REPO}/{head}/{path}/{v}/{package}.installer.yaml")
            candidate=select(app,doc,v)
            candidate.update({"qualification_track":track_name(app),"latest_catalogue_version":latest,
                              "newer_catalogue_version_outside_track":version(latest)>version(v)})
            if version(latest)>version(v):
                latest_doc=get(f"https://raw.githubusercontent.com/{REPO}/{head}/{path}/{latest}/{package}.installer.yaml")
                if latest_doc.get("PackageIdentifier")!=package or str(latest_doc.get("PackageVersion"))!=latest:
                    raise ValueError("Latest manifest identity mismatch")
                candidate["latest_catalogue_x64_formats"]=sorted({x.get("InstallerType",latest_doc.get("InstallerType","unknown")) for x in latest_doc.get("Installers",[]) if x.get("Architecture",latest_doc.get("Architecture"))=="x64"})
                print("UC_RELEASE_TRACK_REVIEW",app,"latest",latest,"formats",candidate["latest_catalogue_x64_formats"],"selected track",v,flush=True)
            result["apps"][app]=candidate
            print("UC_RELEASE_DISCOVERED",app,v,track_name(app),flush=True)
        except Exception as e:
            result["apps"][app]={"state":"discovery_blocked","reason":str(e)[:300],"deployment_approved":False}
            print("UC_RELEASE_BLOCKED",app,str(e)[:300],flush=True)
        output.write_text(json.dumps(result,indent=2))
    assert set(result["apps"])==set(ACTIVE_APPS) and all(x["state"]=="discovered_unverified" for x in result["apps"].values()),"One or more catalogue sources blocked; no release approved"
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
    # Mixed MSIX/MSI manifest and alternate official vendor origin.
    msi="https://download.microsoft.com/download/8f7d1a45-3e9e-44ef-8dae-a58ca302e73f/PowerShell-7.6.11-win-x64.msi"
    ps=doc("powershell",msi);ps["PackageVersion"]="7.6.11.0"
    ps["Installers"].append({"Architecture":"x64","InstallerType":"msix","InstallerUrl":msi.replace("-win-x64.msi",".msixbundle"),"InstallerSha256":"b"*64})
    assert select("powershell",ps,"7.6.11.0")["installer_url"]==msi
    assert not safe_url("powershell","https://download.microsoft.com/other/PowerShell-7.6.11-win-x64.msi","msi")
    assert not safe_url("powershell",msi.replace("x64","arm64"),"msi")
    ps["Installers"][0]["InstallerUrl"]=msi.replace("7.6.11","7.6.10")
    try:select("powershell",ps,"7.6.11.0")
    except ValueError:pass
    else:raise AssertionError("Wrong release payload accepted")
    assert TRACKS["powershell"]==(7,6)
    assert set(ACTIVE_APPS)=={"chrome","powershell","7zip"}
    assert set(ACTIVE_APPS).isdisjoint(DEFERRED_APPS) and set(ACTIVE_APPS)|set(DEFERRED_APPS)==set(APPS)
    print("UC_RELEASE_CATALOGUE_FIXTURES_OK")
if __name__=="__main__":
    self_test()
    if len(sys.argv)>1:discover(pathlib.Path(sys.argv[1]))
