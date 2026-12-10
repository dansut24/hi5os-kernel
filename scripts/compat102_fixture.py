"""Build a restricted registry-only MSI database using msitools, not a custom container."""
import pathlib, subprocess, sys
out=pathlib.Path(sys.argv[1]).resolve()
out.mkdir(parents=True,exist_ok=True)
p=out/'Property.idt'
r=out/'Registry.idt'
p.write_bytes(b"Property\tValue\r\ns72\tl0\r\nProperty\tProperty\r\nHI5PROFILE\tRegistryOnly1\r\nProductName\tHi5 Registry Test\r\nProductCode\t{4E189412-492B-4DB1-8891-F0D050A17F10}\r\nProductVersion\t1.0.0\r\n")
r.write_bytes(b"Registry\tRoot\tKey\tName\tValue\tComponent_\r\ns72\ti2\tl255\tL255\tL0\ts72\r\nRegistry\tRegistry\r\nHi5Version\t1\tSoftware\\Hi5Fixture\tVersion\t#42\tHi5Registry\r\nHi5Label\t1\tSoftware\\Hi5Fixture\tLabel\tmanual-test\tHi5Registry\r\n")
msi=out/'REGTEST.MSI'
if msi.exists():msi.unlink()
for args in [('-s','Hi5 registry-only fixture'),('-i',str(p)),('-i',str(r))]:
    subprocess.run(['msibuild',str(msi),*args],check=True)
for table,needle in [('Property','RegistryOnly1'),('Registry','Hi5Version')]:
    exported=subprocess.check_output(['msiinfo','export',str(msi),table],text=True)
    assert needle in exported
    print(exported)
print('PASS: genuine MSI Property and Registry table exports')
