using System.Collections.Immutable;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Security.Cryptography;
using System.Text.Json;

if(args.Length!=2)throw new ArgumentException("output.jsonl Windows.Win32.winmd");
using var output=new StreamWriter(args[0],false,new System.Text.UTF8Encoding(false));
using var file=File.OpenRead(args[1]);
using var pe=new PEReader(file);
if(!pe.HasMetadata)throw new InvalidDataException("Missing WinMD metadata");
var r=pe.GetMetadataReader(MetadataReaderOptions.None);
var p=new Names();
void Emit(object row)=>output.WriteLine(JsonSerializer.Serialize(row));
Emit(new{kind="source",sha256=Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(args[1]))).ToLowerInvariant()});
int imports=0,types=0;
foreach(var th in r.TypeDefinitions){
    var t=r.GetTypeDefinition(th);
    var name=Names.Definition(r,th);
    if(name=="<Module>")continue;
    var members=new List<object>();
    foreach(var mh in t.GetMethods()){
        var m=r.GetMethodDefinition(mh);
        var sig=m.DecodeSignature(p,null);
        var parameters=m.GetParameters().Select(h=>{
            var a=r.GetParameter(h);
            return new{sequence=a.SequenceNumber,name=r.GetString(a.Name),flags=(int)a.Attributes};
        }).OrderBy(a=>a.sequence).ToArray();
        var api=new{name=r.GetString(m.Name),returnType=sig.ReturnType,parameterTypes=sig.ParameterTypes,parameters,
            callingConvention=sig.Header.CallingConvention.ToString(),signatureHex=Convert.ToHexString(r.GetBlobBytes(m.Signature)),attributes=(int)m.Attributes};
        if((m.Attributes&MethodAttributes.PinvokeImpl)!=0){
            var im=m.GetImport();
            if(im.Module.IsNil||im.Name.IsNil)throw new InvalidDataException(name);
            Emit(new{kind="import",dll=r.GetString(r.GetModuleReference(im.Module).Name),symbol=r.GetString(im.Name),declaringType=name,api,importAttributes=(int)im.Attributes});
            imports++;
        }else members.Add(api);
    }
    var layout=t.GetLayout();
    var fields=t.GetFields().Select(h=>{
        var f=r.GetFieldDefinition(h);var c=f.GetDefaultValue();
        string? constantType=null,constantHex=null;
        if(!c.IsNil){var v=r.GetConstant(c);constantType=v.TypeCode.ToString();constantHex=Convert.ToHexString(r.GetBlobBytes(v.Value));}
        return new{name=r.GetString(f.Name),type=f.DecodeSignature(p,null),offset=f.GetOffset(),attributes=(int)f.Attributes,constantType,constantHex};
    }).ToArray();
    Emit(new{kind="type",name,attributes=(int)t.Attributes,baseType=t.BaseType.IsNil?null:p.Resolve(r,t.BaseType),packing=layout.PackingSize,size=layout.Size,fields,members,
        interfaces=t.GetInterfaceImplementations().Select(h=>p.Resolve(r,r.GetInterfaceImplementation(h).Interface)).ToArray()});
    types++;
}
if(imports<10000||types<1000)throw new InvalidDataException($"Incomplete metadata {imports} {types}");
Console.WriteLine($"HI5COMPAT_WINMD_EXTRACT_OK {imports} imports {types} types");

sealed class Names:ISignatureTypeProvider<string,object?>{
    static string Join(string ns,string name)=>ns.Length==0?name:ns+"."+name;
    public static string Definition(MetadataReader r,TypeDefinitionHandle h){
        var t=r.GetTypeDefinition(h);var parent=t.GetDeclaringType();
        return parent.IsNil?Join(r.GetString(t.Namespace),r.GetString(t.Name)):Definition(r,parent)+"+"+r.GetString(t.Name);
    }
    public string Resolve(MetadataReader r,EntityHandle h)=>h.Kind switch{
        HandleKind.TypeDefinition=>GetTypeFromDefinition(r,(TypeDefinitionHandle)h,0),
        HandleKind.TypeReference=>GetTypeFromReference(r,(TypeReferenceHandle)h,0),
        HandleKind.TypeSpecification=>GetTypeFromSpecification(r,null,(TypeSpecificationHandle)h,0),
        _=>throw new InvalidDataException(h.Kind.ToString())
    };
    public string GetTypeFromDefinition(MetadataReader r,TypeDefinitionHandle h,byte rawTypeKind)=>Definition(r,h);
    public string GetTypeFromReference(MetadataReader r,TypeReferenceHandle h,byte rawTypeKind){
        var t=r.GetTypeReference(h);
        return t.ResolutionScope.Kind==HandleKind.TypeReference?GetTypeFromReference(r,(TypeReferenceHandle)t.ResolutionScope,0)+"+"+r.GetString(t.Name):Join(r.GetString(t.Namespace),r.GetString(t.Name));
    }
    public string GetTypeFromSpecification(MetadataReader r,object? context,TypeSpecificationHandle h,byte rawTypeKind)=>r.GetTypeSpecification(h).DecodeSignature(this,context);
    public string GetPrimitiveType(PrimitiveTypeCode c)=>c.ToString();
    public string GetPointerType(string t)=>t+"*";
    public string GetByReferenceType(string t)=>t+"&";
    public string GetSZArrayType(string t)=>t+"[]";
    public string GetArrayType(string t,ArrayShape s)=>t+"[rank="+s.Rank+";sizes="+string.Join(",",s.Sizes)+";lower="+string.Join(",",s.LowerBounds)+"]";
    public string GetGenericInstantiation(string t,ImmutableArray<string> a)=>t+"<"+string.Join(",",a)+">";
    public string GetGenericMethodParameter(object? c,int i)=>"!!"+i;
    public string GetGenericTypeParameter(object? c,int i)=>"!"+i;
    public string GetModifiedType(string modifier,string t,bool required)=>t+(required?" modreq(":" modopt(")+modifier+")";
    public string GetPinnedType(string t)=>t+" pinned";
    public string GetFunctionPointerType(MethodSignature<string> sig)=>"fn["+sig.Header.CallingConvention+"]("+string.Join(",",sig.ParameterTypes)+")->"+sig.ReturnType;
}
