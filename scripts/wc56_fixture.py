"""Generate a real bounded declarative MSI fixture with msitools."""
import pathlib, subprocess, sys
p=pathlib.Path(sys.argv[1]).resolve();p.mkdir(parents=True,exist_ok=True)
tables={
"Property": "Property\tValue\ns72\tl0\nProperty\tProperty\nHI5PROFILE\tActionRegistry1\nProductName\tHi5 Action Test\nProductCode\t{4E189412-492B-4DB1-8891-F0D050A17F11}\nSeed\twc6\n",
"CustomAction": "Action\tType\tSource\tTarget\tExtendedType\ns72\ti2\tS72\tS255\tI4\nCustomAction\tAction\nSetLabel\t51\tLabel\t[Seed]-live\t\nSetVersion\t51\tVersion\t42\t\n",
"InstallExecuteSequence": "Action\tCondition\tSequence\ns72\tS255\tI2\nInstallExecuteSequence\tAction\nSetLabel\t\t10\nSetVersion\t\t20\nWriteRegistryValues\t\t30\n",
"Registry": "Registry\tRoot\tKey\tName\tValue\tComponent_\ns72\ti2\tl255\tL255\tL0\ts72\nRegistry\tRegistry\nHi5Version\t1\tSoftware\\Hi5Fixture\tVersion\t#[Version]\tHi5Registry\nHi5Label\t1\tSoftware\\Hi5Fixture\tLabel\t[Label]\tHi5Registry\n"}
for name,txt in tables.items():(p/(name+".idt")).write_bytes(txt.replace("\n","\r\n").encode("ascii"))
for name,bad in [("ACTION.MSI",False),("BADACT.MSI",True)]:
    m=p/name;m.unlink(missing_ok=True);subprocess.run(["msibuild",str(m),"-s","Hi5 action fixture"],check=True)
    for table in tables:
        path=p/(table+".idt")
        if bad and table=="InstallExecuteSequence":
            path=p/"bad.idt";path.write_bytes(tables[table].replace("SetVersion\t\t20","SetVersion\tUNKNOWN\t20").replace("\n","\r\n").encode("ascii"))
        subprocess.run(["msibuild",str(m),"-i",str(path)],check=True)
    for table in tables:subprocess.run(["msiinfo","export",str(m),table],check=True)
