"""Compare native file-backed plan with independent pefile inventory."""
import collections,json,pathlib,sys
inv=json.loads(pathlib.Path(sys.argv[1]).read_text())
plans={};imports=collections.defaultdict(list);pages=collections.defaultdict(dict)
for line in pathlib.Path(sys.argv[2]).read_text().splitlines():
    fields=line.split("|")
    if fields[0]=="PLAN":
        _,name,image,res,eager,count=fields
        plans[name]=tuple(map(int,(image,res,eager,count)))
    elif fields[0]=="PAGE":
        _,name,rva,access,digest=fields
        assert rva not in pages[name]
        pages[name][rva]=[access,digest]
    elif fields[0]=="IMPORT":
        _,name,dll,symbol,delay=fields
        imports[name].append((dll.lower(),symbol,delay=="true"))
assert plans.keys()==inv.keys()
for name,v in inv.items():
    expected=[(row["dll"].lower(),symbol,key=="DIRECTORY_ENTRY_DELAY_IMPORT") for key,rows in v["imports"].items() for row in rows for symbol in row["symbols"]]
    image,res,eager,count=plans[name]
    assert image==v["image_bytes"] and count==len(expected)
    actual=collections.Counter(imports[name]);reference=collections.Counter(expected)
    if actual!=reference:
        raise AssertionError(f"{name}: missing imports {dict(reference-actual)}; unexpected imports {dict(actual-reference)}")
    ordinals=sum(symbol.startswith("#") for _,symbol,_ in expected)
    print(f"PASS: {name}: {ordinals} ordinal imports compared by original ordinal identity")
    assert res==max((max(s["virtual_bytes"],s["raw_bytes"]) for s in v["sections"] if s["name"]==".rsrc"),default=0)
    assert pages[name]==v["page_samples"], f"{name}: file-backed page mismatch"
    print(f"PASS: {name}: {len(pages[name])} independently verified file-backed page samples")
    assert 0<eager<=image
    print(f"PASS: {name}: {count} exact imports; {image} image bytes; {res} resource bytes; {eager} proposed eager bytes")
