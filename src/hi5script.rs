//! Hi5Script 0.8 development: trusted document snapshot and bounded DOM bridge.
//! Trusted fixtures only until a user-mode worker and broker are qualified.
//! Deliberately limited ECMAScript subset; unsupported grammar fails closed.
//! No JIT, external engine, ambient capabilities, or automatic semicolon insertion.
use alloc::{vec::Vec,collections::VecDeque};

const SOURCE_MAX:usize=8192;
const TOKEN_MAX:usize=4096;
const CODE_MAX:usize=4096;
const VAR_MAX:usize=64;
const STACK_MAX:usize=128;
const DEPTH_MAX:usize=32;
const FUEL_MAX:u32=50_000;
const CALL_MAX:usize=24;
const ARG_MAX:usize=16;
const HANDLER_MAX:usize=24;
const JOB_MAX:usize=128;
const JOB_TOTAL:usize=512;
const REACTION_MAX:usize=32;
const DOM_MAX:usize=64;
const LISTENER_MAX:usize=32;

#[derive(Debug,Clone,PartialEq)]
pub enum Value{Undefined,Null,Number(f64),Bool(bool),Text(Vec<u16>),Array,Object,Function,Promise}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Error{Syntax,Unsupported,UnknownName,DuplicateName,ReadOnly,Uninitialized,Type,Limit,Fuel,Cancelled,Bytecode,Thrown}
type Res<T>=Result<T,Error>;
#[derive(Debug,Clone,Copy,PartialEq)]
enum Atom{Uninitialized,Undefined,Null,Number(f64),Bool(bool),Ref(usize),Native(Native),Dom(usize),DomMethod(usize,DomOp)}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
enum Native{Object,Array,Math,Number,Promise,Resolve,Reject,QueueMicrotask,Create,GetPrototypeOf,SetPrototypeOf,HasOwn,IsArray,Abs,Min,Max,IsFinite,IsNaN,Document,GetById,QuerySelector,CreateElement}
impl Native{
    fn namespace(n:&str)->Option<Self>{
        match n{"Object"=>Some(Self::Object),"Array"=>Some(Self::Array),"Math"=>Some(Self::Math),"Number"=>Some(Self::Number),"Promise"=>Some(Self::Promise),"queueMicrotask"=>Some(Self::QueueMicrotask),"document"=>Some(Self::Document),_=>None}
    }
    fn is_namespace(self)->bool{matches!(self,Self::Object|Self::Array|Self::Math|Self::Number|Self::Promise|Self::Document)}
}
// A deliberately small, inert snapshot of a single document. Handles are
// indices local to this evaluation, never kernel addresses. Only flat text
// elements and body append are supported. No HTML injection, URL attributes,
// script creation, arbitrary host calls, or actual OS input.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
enum DomOp{Append,SetAttr,GetAttr,Listen}
#[derive(Clone,Copy)]
enum Field{Id,Class,Title,Text}
fn unit_eq(v:&[u16],s:&str)->bool{v.iter().copied().eq(s.encode_utf16())}
fn copy_units(s:&[u16])->Res<Vec<u16>>{
    if s.len()>STRING_MAX{return Err(Error::Limit);}
    let mut v=Vec::new();v.try_reserve_exact(s.len()).map_err(|_|Error::Limit)?;
    v.extend_from_slice(s);Ok(v)
}
fn utf16(s:&str)->Res<Vec<u16>>{
    let n=s.encode_utf16().count();if n>STRING_MAX{return Err(Error::Limit);}
    let mut v=Vec::new();v.try_reserve_exact(n).map_err(|_|Error::Limit)?;
    v.extend(s.encode_utf16());Ok(v)
}
fn attr_field(key:&[u16])->Res<Field>{
    if unit_eq(key,"id"){Ok(Field::Id)}
    else if unit_eq(key,"class"){Ok(Field::Class)}
    else if unit_eq(key,"title"){Ok(Field::Title)}
    else{Err(Error::Unsupported)}
}
fn allowed_tag(s:&[u16])->Res<&'static str>{
    for t in ["P","DIV","SPAN","H1","BUTTON"]{
        if s.len()==t.len()&&s.iter().zip(t.bytes()).all(|(&u,b)|u==b as u16||u==b.to_ascii_lowercase()as u16){return Ok(t);}
    }
    Err(Error::Unsupported)
}
struct DomNode{tag:&'static str,id:Option<Vec<u16>>,class:Option<Vec<u16>>,title:Option<Vec<u16>>,text:Vec<u16>,attached:bool}
impl DomNode{
    fn new(tag:&'static str)->Self{Self{tag,id:None,class:None,title:None,text:Vec::new(),attached:false}}
    fn field(&self,f:Field)->Option<&[u16]>{
        match f{Field::Id=>self.id.as_deref(),Field::Class=>self.class.as_deref(),Field::Title=>self.title.as_deref(),Field::Text=>Some(&self.text)}
    }
    fn write(&mut self,f:Field,v:Vec<u16>){
        match f{Field::Id=>self.id=Some(v),Field::Class=>self.class=Some(v),Field::Title=>self.title=Some(v),Field::Text=>self.text=v}
    }
}
pub struct Dom{nodes:Vec<DomNode>,order:Vec<usize>}
impl Dom{
    pub fn new()->Res<Self>{
        let mut nodes=Vec::new();let mut order=Vec::new();
        nodes.try_reserve_exact(DOM_MAX).map_err(|_|Error::Limit)?;
        order.try_reserve_exact(DOM_MAX).map_err(|_|Error::Limit)?;
        let mut body=DomNode::new("BODY");body.attached=true;nodes.push(body);
        Ok(Self{nodes,order})
    }
    fn node(&self,i:usize)->Res<&DomNode>{self.nodes.get(i).ok_or(Error::Bytecode)}
    fn create(&mut self,tag:&'static str)->Res<usize>{
        if self.nodes.len()>=DOM_MAX{return Err(Error::Limit);}
        let i=self.nodes.len();self.nodes.push(DomNode::new(tag));Ok(i)
    }
    fn append(&mut self,parent:usize,child:usize)->Res<()>{
        if parent!=0||child==0{return Err(Error::Unsupported);}
        let c=self.nodes.get_mut(child).ok_or(Error::Bytecode)?;
        // Existing children cannot be moved in this first bridge.
        if c.attached{return Err(Error::Unsupported);}
        c.attached=true;self.order.push(child);Ok(())
    }
    pub fn seed(&mut self,tag:&str,id:&str,text:&str)->Res<usize>{
        let tag=allowed_tag(&utf16(tag)?)?;
        let i=self.create(tag)?;
        if !id.is_empty(){self.nodes[i].id=Some(utf16(id)?);}
        self.nodes[i].text=utf16(text)?;self.append(0,i)?;Ok(i)
    }
    fn by_id(&self,id:&[u16])->Option<usize>{
        if id.is_empty(){return None;}
        self.order.iter().copied().find(|&i|self.nodes[i].id.as_deref()==Some(id))
    }
    pub fn text(&self,i:usize)->Option<&[u16]>{self.nodes.get(i).map(|n|n.text.as_slice())}
    pub fn id(&self,i:usize)->Option<&[u16]>{self.nodes.get(i)?.id.as_deref()}
    pub fn tag(&self,i:usize)->Option<&'static str>{self.nodes.get(i).map(|n|n.tag)}
    pub fn order(&self)->&[usize]{&self.order}
}
const HEAP_MAX:usize=256;
const STRING_MAX:usize=2048;
const COLLECTION_MAX:usize=64;
#[derive(Debug,Clone,Copy,PartialEq)]
enum Token<'a>{
    Num(f64),Name(&'a str),Text(&'a str),Let,Const,True,False,Null,Undefined,If,Else,While,Function,Return,Try,Catch,Throw,
    LParen,RParen,LBrace,RBrace,LBracket,RBracket,Comma,Colon,Dot,Semi,Assign,Plus,Minus,Star,Slash,Mod,
    Not,Eq,Ne,Lt,Le,Gt,Ge,And,Or,Arrow,Eof
}
fn first(b:u8)->bool{b.is_ascii_alphabetic()||b==b'_'||b==b'$'}
fn rest(b:u8)->bool{first(b)||b.is_ascii_digit()}
fn lex(src:&str)->Res<Vec<Token<'_>>>{
    if src.len()>SOURCE_MAX{return Err(Error::Limit);}
    let b=src.as_bytes();let mut out=Vec::new();
    out.try_reserve_exact(TOKEN_MAX).map_err(|_|Error::Limit)?;
    let mut i=0;
    while i<b.len(){
        if b[i].is_ascii_whitespace(){i+=1;continue;}
        if b[i..].starts_with(b"//"){
            i+=2;while i<b.len()&&b[i]!=b'\n'{i+=1;}continue;
        }
        if b[i..].starts_with(b"/*"){
            i+=2;while i+1<b.len()&&!b[i..].starts_with(b"*/"){i+=1;}
            if i+1>=b.len(){return Err(Error::Syntax);}i+=2;continue;
        }
        if out.len()+1>=TOKEN_MAX{return Err(Error::Limit);}
        let start=i;
        let t=if first(b[i]){
            i+=1;while i<b.len()&&rest(b[i]){i+=1;}
            match &src[start..i]{
                "let"=>Token::Let,"const"=>Token::Const,"true"=>Token::True,"false"=>Token::False,
                "if"=>Token::If,"else"=>Token::Else,"while"=>Token::While,
                "null"=>Token::Null,"undefined"=>Token::Undefined,
                "function"=>Token::Function,"return"=>Token::Return,
                "try"=>Token::Try,"catch"=>Token::Catch,"throw"=>Token::Throw,
                "var"|"class"|"new"|"for"|"do"|
                "switch"|"break"|"continue"|"finally"|"this"|"delete"|
                "typeof"|"void"|"instanceof"|"in"|"import"|"export"|"super"|"yield"|"await"|
                "enum"|"with"|"debugger"|"implements"|"interface"|"package"|"private"|"protected"|
                "public"|"static"=>return Err(Error::Unsupported),
                s=>Token::Name(s)
            }
        }else if b[i].is_ascii_digit(){
            i+=1;while i<b.len()&&b[i].is_ascii_digit(){i+=1;}
            if i<b.len()&&b[i]==b'.'{i+=1;while i<b.len()&&b[i].is_ascii_digit(){i+=1;}}
            if b[start]==b'0'&&b.get(start+1).is_some_and(|x|x.is_ascii_digit()){return Err(Error::Unsupported);}
            if i<b.len()&&first(b[i]){return Err(Error::Unsupported);}
            Token::Num(src[start..i].parse::<f64>().map_err(|_|Error::Syntax)?)
        }else if matches!(b[i],b'\''|b'"'){
            let quote=b[i];i+=1;let start=i;
            while i<b.len()&&b[i]!=quote{
                if matches!(b[i],b'\n'|b'\r'){return Err(Error::Syntax);}
                if b[i]==b'\\'{i+=1;if i>=b.len()||matches!(b[i],b'\n'|b'\r'){return Err(Error::Syntax);}}
                i+=1;
            }
            if i>=b.len(){return Err(Error::Syntax);}
            let raw=&src[start..i];i+=1;decode(raw)?;Token::Text(raw)
        }else if b[i..].starts_with(b"&&"){i+=2;Token::And}
        else if b[i..].starts_with(b"||"){i+=2;Token::Or}
        else if b[i..].starts_with(b"=>"){i+=2;Token::Arrow}
        else if b[i..].starts_with(b"==="){i+=3;Token::Eq}
        else if b[i..].starts_with(b"!=="){i+=3;Token::Ne}
        else if b[i..].starts_with(b"<="){i+=2;Token::Le}
        else if b[i..].starts_with(b">="){i+=2;Token::Ge}
        else{
            // Reject unsupported multi-character operators rather than reinterpret them.
            if [b"==".as_slice(),b"!=",b"++",b"--",b"**",b"+=",b"-=",b"*=",b"/=",b"%=",b"<<",b">>"]
                .iter().any(|p|b[i..].starts_with(p)){return Err(Error::Unsupported);}
            i+=1;match b[start]{
                b'('=>Token::LParen,b')'=>Token::RParen,b'{'=>Token::LBrace,b'}'=>Token::RBrace,
                b'['=>Token::LBracket,b']'=>Token::RBracket,b','=>Token::Comma,b':'=>Token::Colon,b'.'=>Token::Dot,
                b';'=>Token::Semi,b'='=>Token::Assign,b'+'=>Token::Plus,b'-'=>Token::Minus,
                b'*'=>Token::Star,b'/'=>Token::Slash,b'%'=>Token::Mod,b'!'=>Token::Not,
                b'<'=>Token::Lt,b'>'=>Token::Gt,_=>return Err(Error::Unsupported)
            }
        };
        out.push(t);
    }
    out.push(Token::Eof);Ok(out)
}
fn decode(raw:&str)->Res<Vec<u16>>{
    if raw.len()>STRING_MAX*4{return Err(Error::Limit);}
    let mut out=Vec::new();out.try_reserve_exact(raw.len().min(STRING_MAX)).map_err(|_|Error::Limit)?;
    let mut it=raw.chars();
    while let Some(c)=it.next(){
        let mut units=[0u16;2];
        let n=if c=='\\'{
            let e=it.next().ok_or(Error::Syntax)?;
            units[0]=match e{
                '\\'=>92,'\''=>39,'"'=>34,'n'=>10,'r'=>13,'t'=>9,'b'=>8,'f'=>12,'v'=>11,
                'u'=>{let mut v=0u16;for _ in 0..4{v=(v<<4)|it.next().and_then(|c|c.to_digit(16)).ok_or(Error::Syntax)? as u16;}v},
                _=>return Err(Error::Unsupported)
            };1
        }else{
            if matches!(c,'\u{2028}'|'\u{2029}'){return Err(Error::Unsupported);}
            c.encode_utf16(&mut units).len()
        };
        if out.len()+n>STRING_MAX{return Err(Error::Limit);}
        out.try_reserve(n).map_err(|_|Error::Limit)?;out.extend_from_slice(&units[..n]);
    }
    Ok(out)
}
#[derive(Debug,Clone,Copy)]
enum Op<'a>{
    Push(Atom),Text(&'a str),Load(usize),Init(usize),Store(usize),Reset(usize),Forget(usize),Complete,Clear,Dup,Drop,
    Array(usize),Object(usize),Get,Set,
    Function(FnInfo),Call(usize),Return,Try(usize),EndTry,Throw,
    Neg,Not,Add,Sub,Mul,Div,Mod,Eq,Ne,Lt,Le,Gt,Ge,
    Jump(usize),JumpFalse(usize),JumpTrue(usize),Halt
}
#[derive(Debug,Clone,Copy)]
struct FnInfo{entry:usize,first:usize,end:usize,params:usize,capture:u64}
struct Compiler<'a>{
    tokens:Vec<Token<'a>>,pos:usize,code:Vec<Op<'a>>,names:Vec<(&'a str,bool,usize)>,next_slot:usize,scope:usize,in_function:bool,fn_depth:usize
}
impl<'a> Compiler<'a>{
    fn new(tokens:Vec<Token<'a>>)->Res<Self>{
        let mut code=Vec::new();let mut names=Vec::new();
        code.try_reserve_exact(CODE_MAX).map_err(|_|Error::Limit)?;
        names.try_reserve_exact(VAR_MAX).map_err(|_|Error::Limit)?;
        Ok(Self{tokens,pos:0,code,names,next_slot:0,scope:0,in_function:false,fn_depth:0})
    }
    fn peek(&self)->Token<'a>{self.tokens.get(self.pos).copied().unwrap_or(Token::Eof)}
    fn take(&mut self)->Token<'a>{let t=self.peek();if t!=Token::Eof{self.pos+=1;}t}
    fn eat(&mut self,t:Token<'a>)->bool{if self.peek()==t{self.take();true}else{false}}
    fn expect(&mut self,t:Token<'a>)->Res<()>{if self.eat(t){Ok(())}else{Err(Error::Syntax)}}
    fn emit(&mut self,op:Op<'a>)->Res<usize>{
        if self.code.len()>=CODE_MAX{return Err(Error::Limit);}
        let i=self.code.len();self.code.push(op);Ok(i)
    }
    fn binding(&self,n:&str)->Res<(usize,bool)>{
        self.names.iter().rev().find(|(s,_,_)|*s==n).map(|(_,c,i)|(*i,*c)).ok_or(Error::UnknownName)
    }
    fn slot(&self,n:&str)->Res<usize>{Ok(self.binding(n)?.0)}
    // Predeclare direct lexical bindings so an inner declaration shadows an
    // outer name even before initialization. Braced children are scanned
    // only when entered by the parser. Fixed slots; no closure capture yet.
    fn predeclare(&mut self)->Res<()>{
        let mut nesting=0usize;let mut i=self.pos;
        loop{
            let t=*self.tokens.get(i).ok_or(Error::Syntax)?;
            match t{
                Token::Eof=>break,
                Token::RBrace if nesting==0=>break,
                Token::LBrace=>nesting+=1,
                Token::RBrace=>nesting-=1,
                Token::Let|Token::Const|Token::Function if nesting==0 && (t!=Token::Function||matches!(self.tokens.get(i+1),Some(Token::Name(_))))=>{
                    let Some(Token::Name(n))=self.tokens.get(i+1).copied()else{return Err(Error::Syntax);};
                    if self.names[self.scope..].iter().any(|(s,_,_)|*s==n){return Err(Error::DuplicateName);}
                    if self.next_slot>=VAR_MAX{return Err(Error::Limit);}
                    let slot=self.next_slot;self.next_slot+=1;
                    self.names.push((n,t==Token::Const||t==Token::Function,slot));self.emit(Op::Reset(slot))?;
                }
                _=>{}
            }
            i+=1;
        }
        Ok(())
    }
    fn depth(d:usize)->Res<()>{if d>DEPTH_MAX{Err(Error::Limit)}else{Ok(())}}
    fn compile(mut self,probe:Option<&str>)->Res<(Vec<Op<'a>>,Option<usize>)>{
        self.predeclare()?;
        let slot=match probe{Some(n)=>Some(self.slot(n)?),None=>None};
        while self.peek()!=Token::Eof{self.statement(0)?;}
        self.emit(Op::Halt)?;Ok((self.code,slot))
    }
    fn block(&mut self,d:usize)->Res<()>{
        Self::depth(d)?;self.expect(Token::LBrace)?;
        let previous=self.scope;let start=self.names.len();self.scope=start;self.predeclare()?;
        while self.peek()!=Token::RBrace{
            if self.peek()==Token::Eof{return Err(Error::Syntax);}
            self.statement(d)?;
        }
        self.expect(Token::RBrace)?;
        for i in start..self.names.len(){let slot=self.names[i].2;self.emit(Op::Forget(slot))?;}
        self.names.truncate(start);self.scope=previous;Ok(())
    }
    // All visible lexical bindings are captured by reference. Unique
    // compiler slots plus fresh binding cells support recursive activations
    // and escaping closures. Declaration hoisting remains unsupported.
    fn function(&mut self,depth:usize,declaration:bool,arrow:bool,single:Option<&'a str>)->Res<()>{
        Self::depth(depth)?;
        if self.fn_depth>=12{return Err(Error::Limit);}self.fn_depth+=1;
        let slot=if declaration{
            let Token::Name(name)=self.take()else{return Err(Error::Syntax);};
            Some(self.slot(name)?)
        }else{None};
        if single.is_none(){self.expect(Token::LParen)?;}
        let skip=self.emit(Op::Jump(0))?;
        let first=self.next_slot;let old_scope=self.scope;let start=self.names.len();
        let old_function=self.in_function;
        let mut capture=0u64;for &(_,_,slot) in &self.names{capture|=1u64<<slot;}
        self.scope=start;self.in_function=true;
        let mut params=0;
        if let Some(n)=single{
            if self.next_slot>=VAR_MAX{return Err(Error::Limit);}
            let i=self.next_slot;self.next_slot+=1;self.names.push((n,false,i));params=1;
        }else if self.peek()!=Token::RParen{loop{
            if params>=ARG_MAX||self.next_slot>=VAR_MAX{return Err(Error::Limit);}
            let Token::Name(n)=self.take()else{return Err(Error::Unsupported);};
            if self.names[start..].iter().any(|(s,_,_)|*s==n){return Err(Error::DuplicateName);}
            let i=self.next_slot;self.next_slot+=1;
            self.names.push((n,false,i));params+=1;
            if !self.eat(Token::Comma){break;}
        }}
        if single.is_none(){self.expect(Token::RParen)?;}
        if arrow{self.expect(Token::Arrow)?;}
        let entry=self.code.len();
        if arrow&&self.peek()!=Token::LBrace{
            self.expr(0,depth+1)?;self.emit(Op::Return)?;
        }else{
            self.expect(Token::LBrace)?;self.predeclare()?;
            while self.peek()!=Token::RBrace{
                if self.peek()==Token::Eof{return Err(Error::Syntax);}
                self.statement(depth+1)?;
            }
            self.expect(Token::RBrace)?;
            self.emit(Op::Push(Atom::Undefined))?;self.emit(Op::Return)?;
        }
        let info=FnInfo{entry,first,end:self.next_slot,params,capture};
        self.names.truncate(start);self.scope=old_scope;self.in_function=old_function;self.fn_depth-=1;
        self.code[skip]=Op::Jump(self.code.len());
        self.emit(Op::Function(info))?;
        if let Some(slot)=slot{self.emit(Op::Init(slot))?;self.emit(Op::Clear)?;}
        Ok(())
    }
    fn try_statement(&mut self,d:usize)->Res<()>{
        self.expect(Token::Try)?;
        let handler=self.emit(Op::Try(0))?;
        self.block(d+1)?;
        self.emit(Op::EndTry)?;
        let skip=self.emit(Op::Jump(0))?;
        self.expect(Token::Catch)?;self.expect(Token::LParen)?;
        let Token::Name(n)=self.take()else{return Err(Error::Syntax);};
        self.expect(Token::RParen)?;self.expect(Token::LBrace)?;
        let target=self.code.len();self.code[handler]=Op::Try(target);
        let old=self.scope;let start=self.names.len();self.scope=start;
        if self.next_slot>=VAR_MAX{return Err(Error::Limit);}
        let slot=self.next_slot;self.next_slot+=1;
        self.names.push((n,false,slot));self.emit(Op::Reset(slot))?;self.emit(Op::Init(slot))?;
        self.predeclare()?;
        while self.peek()!=Token::RBrace{
            if self.peek()==Token::Eof{return Err(Error::Syntax);}
            self.statement(d+1)?;
        }
        self.expect(Token::RBrace)?;
        for i in start..self.names.len(){let slot=self.names[i].2;self.emit(Op::Forget(slot))?;}
        self.names.truncate(start);self.scope=old;
        self.code[skip]=Op::Jump(self.code.len());Ok(())
    }
    fn statement(&mut self,d:usize)->Res<()>{
        Self::depth(d)?;
        match self.peek(){
            Token::Function=>{self.take();self.function(d,true,false,None)?;}
            Token::Try=>{self.try_statement(d)?;}
            Token::Throw=>{
                self.take();self.expr(0,0)?;self.expect(Token::Semi)?;self.emit(Op::Throw)?;
            }
            Token::Return=>{
                if !self.in_function{return Err(Error::Syntax);}
                self.take();
                if self.peek()==Token::Semi{self.emit(Op::Push(Atom::Undefined))?;}
                else{self.expr(0,0)?;}
                self.expect(Token::Semi)?;self.emit(Op::Return)?;
            }
            Token::Let|Token::Const=>{
                self.take();
                let Token::Name(n)=self.take()else{return Err(Error::Syntax);};
                let i=self.names[self.scope..].iter().find(|(s,_,_)|*s==n).map(|(_,_,i)|*i).ok_or(Error::Syntax)?;
                self.expect(Token::Assign)?;self.expr(0,0)?;self.expect(Token::Semi)?;
                self.emit(Op::Init(i))?;self.emit(Op::Clear)?;
            }
            Token::If=>{
                self.take();self.expect(Token::LParen)?;self.expr(0,0)?;self.expect(Token::RParen)?;
                let j=self.emit(Op::JumpFalse(0))?;
                self.block(d+1)?;
                if self.eat(Token::Else){
                    let end=self.emit(Op::Jump(0))?;let target=self.code.len();
                    self.code[j]=Op::JumpFalse(target);self.block(d+1)?;
                    let target=self.code.len();self.code[end]=Op::Jump(target);
                }else{let target=self.code.len();self.code[j]=Op::JumpFalse(target);}
            }
            Token::While=>{
                self.take();let start=self.code.len();
                self.expect(Token::LParen)?;self.expr(0,0)?;self.expect(Token::RParen)?;
                let j=self.emit(Op::JumpFalse(0))?;self.block(d+1)?;
                self.emit(Op::Jump(start))?;let target=self.code.len();self.code[j]=Op::JumpFalse(target);
            }
            Token::LBrace=>self.block(d+1)?,
            Token::Semi=>{self.take();}
            Token::Name(n) if self.tokens.get(self.pos+1)==Some(&Token::Assign)=>{
                self.take();self.take();let (i,constant)=self.binding(n)?;
                if constant{return Err(Error::ReadOnly);}
                self.expr(0,0)?;self.expect(Token::Semi)?;
                self.emit(Op::Store(i))?;self.emit(Op::Load(i))?;self.emit(Op::Complete)?;
            }
            _=>{
                self.expr(0,0)?;self.expect(Token::Semi)?;self.emit(Op::Complete)?;
            }
        }
        Ok(())
    }
    // ECMAScript property names are IdentifierNames, not just variable
    // identifiers. In particular 'catch' must work after a dot even though
    // it is reserved as a statement keyword. Other supported keywords are
    // accepted here only where the existing lexer/parser can disambiguate
    // them; unsupported reserved words remain a separate language gap.
    fn property_name(&mut self)->Res<&'a str>{
        match self.take(){
            Token::Name(n)=>Ok(n),
            Token::Catch=>Ok("catch"),
            Token::Try=>Ok("try"),
            Token::Throw=>Ok("throw"),
            Token::Return=>Ok("return"),
            Token::If=>Ok("if"),
            Token::Else=>Ok("else"),
            Token::While=>Ok("while"),
            Token::True=>Ok("true"),
            Token::False=>Ok("false"),
            Token::Null=>Ok("null"),
            Token::Undefined=>Ok("undefined"),
            _=>Err(Error::Unsupported)
        }
    }
    fn paren_arrow(&self)->bool{
        if self.peek()!=Token::LParen{return false;}
        let mut i=self.pos+1;
        if self.tokens.get(i)==Some(&Token::RParen){return self.tokens.get(i+1)==Some(&Token::Arrow);}
        for _ in 0..ARG_MAX{
            if !matches!(self.tokens.get(i),Some(Token::Name(_))){return false;}
            i+=1;
            match self.tokens.get(i){
                Some(Token::RParen)=>return self.tokens.get(i+1)==Some(&Token::Arrow),
                Some(Token::Comma)=>i+=1,
                _=>return false
            }
        }
        false
    }
    fn expr(&mut self,min:u8,d:usize)->Res<()>{
        Self::depth(d)?;
        if min==0&&self.paren_arrow(){self.function(d+1,false,true,None)?;return Ok(());}
        if min==0{
            if let Token::Name(n)=self.peek(){
                if self.tokens.get(self.pos+1)==Some(&Token::Arrow){
                    self.take();self.function(d+1,false,true,Some(n))?;return Ok(());
                }
            }
        }
        match self.take(){
            Token::Function=>{self.function(d+1,false,false,None)?;}
            Token::Num(x)=>{self.emit(Op::Push(Atom::Number(x)))?;}
            Token::True=>{self.emit(Op::Push(Atom::Bool(true)))?;}
            Token::False=>{self.emit(Op::Push(Atom::Bool(false)))?;}
            Token::Null=>{self.emit(Op::Push(Atom::Null))?;}
            Token::Undefined=>{self.emit(Op::Push(Atom::Undefined))?;}
            Token::Text(raw)=>{self.emit(Op::Text(raw))?;}
            Token::LBracket=>{
                let mut n=0;
                if self.peek()!=Token::RBracket{loop{
                    if n==COLLECTION_MAX{return Err(Error::Limit);}
                    self.expr(0,d+1)?;n+=1;
                    if !self.eat(Token::Comma)||self.peek()==Token::RBracket{break;}
                }}
                self.expect(Token::RBracket)?;self.emit(Op::Array(n))?;
            }
            Token::LBrace=>{
                let mut n=0;
                if self.peek()!=Token::RBrace{loop{
                    if n==COLLECTION_MAX{return Err(Error::Limit);}
                    let raw=if let Token::Text(n)=self.peek(){self.take();n}else{self.property_name()?};
                    // __proto__ literal semantics require prototypes; reject it.
                    if decode(raw)?.iter().copied().eq("__proto__".encode_utf16()){return Err(Error::Unsupported);}
                    self.emit(Op::Text(raw))?;self.expect(Token::Colon)?;self.expr(0,d+1)?;n+=1;
                    if !self.eat(Token::Comma)||self.peek()==Token::RBrace{break;}
                }}
                self.expect(Token::RBrace)?;self.emit(Op::Object(n))?;
            }
            Token::Name(n)=>{
                if let Ok(slot)=self.slot(n){self.emit(Op::Load(slot))?;}
                else if let Some(native)=Native::namespace(n){self.emit(Op::Push(Atom::Native(native)))?;}
                else{return Err(Error::UnknownName);}
            }
            Token::LParen=>{self.expr(0,d+1)?;self.expect(Token::RParen)?;}
            Token::Minus=>{self.expr(7,d+1)?;self.emit(Op::Neg)?;}
            Token::Not=>{self.expr(7,d+1)?;self.emit(Op::Not)?;}
            _=>return Err(Error::Syntax)
        }
        loop{
            if self.peek()==Token::Dot{
                self.take();let n=self.property_name()?;
                self.emit(Op::Text(n))?;
                if min==0&&self.eat(Token::Assign){
                    self.expr(0,d+1)?;self.emit(Op::Set)?;break;
                }
                self.emit(Op::Get)?;continue;
            }
            if self.eat(Token::LBracket){
                self.expr(0,d+1)?;self.expect(Token::RBracket)?;
                if min==0&&self.eat(Token::Assign){
                    self.expr(0,d+1)?;self.emit(Op::Set)?;break;
                }
                self.emit(Op::Get)?;continue;
            }
            if self.eat(Token::LParen){
                let mut argc=0;
                if self.peek()!=Token::RParen{loop{
                    if argc==ARG_MAX{return Err(Error::Limit);}
                    self.expr(0,d+1)?;argc+=1;
                    if !self.eat(Token::Comma){break;}
                }}
                self.expect(Token::RParen)?;self.emit(Op::Call(argc))?;continue;
            }
            if matches!(self.peek(),Token::And|Token::Or){
                let and=self.peek()==Token::And;let prec=if and{2}else{1};
                if prec<min{break;}
                self.take();self.emit(Op::Dup)?;
                let j=self.emit(if and{Op::JumpFalse(0)}else{Op::JumpTrue(0)})?;
                self.emit(Op::Drop)?;self.expr(prec+1,d+1)?;
                let target=self.code.len();self.code[j]=if and{Op::JumpFalse(target)}else{Op::JumpTrue(target)};
                continue;
            }
            let (prec,op)=match self.peek(){
                Token::Eq=>(3,Op::Eq),Token::Ne=>(3,Op::Ne),
                Token::Lt=>(4,Op::Lt),Token::Le=>(4,Op::Le),
                Token::Gt=>(4,Op::Gt),Token::Ge=>(4,Op::Ge),
                Token::Plus=>(5,Op::Add),Token::Minus=>(5,Op::Sub),
                Token::Star=>(6,Op::Mul),Token::Slash=>(6,Op::Div),Token::Mod=>(6,Op::Mod),
                _=>break
            };
            if prec<min{break;}
            self.take();self.expr(prec+1,d+1)?;self.emit(op)?;
        }
        Ok(())
    }
}
#[derive(Clone,Copy)]
struct Reaction{ok:Atom,err:Atom,child:Atom}
#[derive(Clone,Copy)]
struct Job{callback:Atom,value:Atom,child:Option<Atom>,rejected:bool}
struct PromiseState{settled:Option<(bool,Atom)>,reactions:Vec<Reaction>}
enum Cell{Text(Vec<u16>),Array(Vec<Atom>),Object(Vec<(Atom,Atom)>,Atom),Function(FnInfo,Vec<(usize,Atom)>),Binding(Atom),Promise(PromiseState),PromiseMethod(Atom,bool)}
impl Cell{
    fn edges(&self,mut visit:impl FnMut(Atom)){
        match self{
            Self::Text(_)=>{},
            Self::Binding(a)=>visit(*a),
            Self::PromiseMethod(p,_)=>visit(*p),
            Self::Promise(p)=>{
                if let Some((_,a))=p.settled{visit(a);}
                for r in &p.reactions{visit(r.ok);visit(r.err);visit(r.child);}
            },
            Self::Function(_,v)=>{for &(_,a) in v{visit(a);}},
            Self::Array(v)=>{for &a in v{visit(a);}},
            Self::Object(v,p)=>{visit(*p);for &(k,a) in v{visit(k);visit(a);}}
        }
    }
}
struct CallFrame{resume:usize,base:usize,saved:Vec<Atom>,completion:Atom,handlers:usize}
struct Handler{target:usize,depth:usize,base:usize,vars:Vec<Atom>,completion:Atom}
struct Machine{
    vars:[Atom;VAR_MAX],stack:[Atom;STACK_MAX],sp:usize,completion:Atom,
    heap:Vec<Option<Cell>>,calls:Vec<CallFrame>,handlers:Vec<Handler>,object_proto:Atom,
    jobs:VecDeque<Job>,job_count:usize,active_job:Option<Job>,
    dom:Option<Dom>,listeners:Vec<(usize,Atom)>,click:Option<usize>
}
fn mark(a:Atom,seen:&mut [bool;HEAP_MAX],queue:&mut [usize;HEAP_MAX],tail:&mut usize){
    if let Atom::Ref(i)=a{
        if i<HEAP_MAX&&!seen[i]{seen[i]=true;queue[*tail]=i;*tail+=1;}
    }
}
fn number_index(n:f64)->Option<usize>{
    if n>=0.0&&n<=u32::MAX as f64&&n==(n as usize)as f64{Some(n as usize)}else{None}
}
fn text_index(s:&[u16])->Option<usize>{
    if s.is_empty()||s.len()>10||(s.len()>1&&s[0]==48){return None;}
    let mut n=0usize;
    for &c in s{if !(48..=57).contains(&c){return None;}n=n.checked_mul(10)?.checked_add((c-48)as usize)?;}
    if n<=u32::MAX as usize{Some(n)}else{None}
}
impl Machine{
    fn push(&mut self,v:Atom)->Res<()>{
        if self.sp==STACK_MAX{return Err(Error::Limit);}
        self.stack[self.sp]=v;self.sp+=1;Ok(())
    }
    fn pop(&mut self)->Res<Atom>{
        if self.sp==0{return Err(Error::Bytecode);}
        self.sp-=1;Ok(self.stack[self.sp])
    }
    fn cell(&self,i:usize)->Res<&Cell>{self.heap.get(i).and_then(|c|c.as_ref()).ok_or(Error::Bytecode)}
    fn text(&self,a:Atom)->Option<&[u16]>{
        if let Atom::Ref(i)=a{if let Ok(Cell::Text(s))=self.cell(i){return Some(s);}}None
    }
    // Mark/sweep from live operands, lexical slots and completion. The new
    // cell's edges are also roots, because operands may already be popped.
    fn collect(&mut self,new:&Cell){
        let mut seen=[false;HEAP_MAX];let mut queue=[0;HEAP_MAX];let mut tail=0;let mut head=0;
        for &a in self.vars.iter().chain(self.stack[..self.sp].iter()){mark(a,&mut seen,&mut queue,&mut tail);}
        mark(self.completion,&mut seen,&mut queue,&mut tail);
        mark(self.object_proto,&mut seen,&mut queue,&mut tail);
        for &(_,callback) in &self.listeners{mark(callback,&mut seen,&mut queue,&mut tail);}
        for j in self.jobs.iter().chain(self.active_job.iter()){
            mark(j.callback,&mut seen,&mut queue,&mut tail);
            mark(j.value,&mut seen,&mut queue,&mut tail);
            if let Some(c)=j.child{mark(c,&mut seen,&mut queue,&mut tail);}
        }
        for frame in &self.calls{
            mark(frame.completion,&mut seen,&mut queue,&mut tail);
            for &a in &frame.saved{mark(a,&mut seen,&mut queue,&mut tail);}
        }
        for h in &self.handlers{
            mark(h.completion,&mut seen,&mut queue,&mut tail);
            for &a in &h.vars{mark(a,&mut seen,&mut queue,&mut tail);}
        }
        new.edges(|a|mark(a,&mut seen,&mut queue,&mut tail));
        while head<tail{
            let i=queue[head];head+=1;
            if let Some(Some(c))=self.heap.get(i){c.edges(|a|mark(a,&mut seen,&mut queue,&mut tail));}
        }
        for (i,slot) in self.heap.iter_mut().enumerate(){if !seen[i]{*slot=None;}}
    }
    fn allocate(&mut self,c:Cell)->Res<Atom>{
        if self.heap.iter().all(|c|c.is_some()){self.collect(&c);}
        let i=self.heap.iter().position(|c|c.is_none()).ok_or(Error::Limit)?;
        self.heap[i]=Some(c);Ok(Atom::Ref(i))
    }
    fn truth(&self,a:Atom)->Res<bool>{
        Ok(match a{
            Atom::Uninitialized=>return Err(Error::Uninitialized),
            Atom::Undefined|Atom::Null=>false,Atom::Bool(b)=>b,Atom::Number(n)=>n!=0.0&&!n.is_nan(),
            Atom::Native(_)|Atom::Dom(_)|Atom::DomMethod(..)=>true,
            Atom::Ref(i)=>match self.cell(i)?{Cell::Text(s)=>!s.is_empty(),_=>true}
        })
    }
    fn equal(&self,a:Atom,b:Atom)->bool{
        match (self.text(a),self.text(b)){(Some(x),Some(y))=>x==y,_=>a==b}
    }
    fn result(&self,a:Atom)->Res<Value>{
        Ok(match a{
            Atom::Uninitialized=>return Err(Error::Uninitialized),
            Atom::Undefined=>Value::Undefined,Atom::Null=>Value::Null,Atom::Bool(b)=>Value::Bool(b),Atom::Number(n)=>Value::Number(n),
            Atom::Native(n)=>if n.is_namespace(){Value::Object}else{Value::Function},
            Atom::Dom(_)=>Value::Object,Atom::DomMethod(..)=>Value::Function,
            Atom::Ref(i)=>match self.cell(i)?{
                Cell::Text(s)=>{let mut out=Vec::new();out.try_reserve_exact(s.len()).map_err(|_|Error::Limit)?;out.extend_from_slice(s);Value::Text(out)},
                Cell::Array(_)=>Value::Array,Cell::Object(..)=>Value::Object,Cell::Function(..)|Cell::PromiseMethod(..)=>Value::Function,Cell::Promise(_)=>Value::Promise,Cell::Binding(_)=>return Err(Error::Bytecode)
            }
        })
    }
    fn get(&mut self,base:Atom,key:Atom)->Res<Atom>{
        if let Atom::Native(n)=base{return self.native_property(n,key);}
        if let Atom::Dom(i)=base{return self.dom_get(i,key);}
        let Atom::Ref(i)=base else{return Err(Error::Type);};
        let k=self.text(key);
        let length=k.is_some_and(|s|s.iter().copied().eq("length".encode_utf16()));
        let index=match key{Atom::Number(n)=>number_index(n),_=>k.and_then(text_index)};
        match self.cell(i)?{
            Cell::Text(s)=>{
                if length{return Ok(Atom::Number(s.len()as f64));}
                if let Some(&unit)=index.and_then(|n|s.get(n)){
                    let mut v=Vec::new();v.try_reserve_exact(1).map_err(|_|Error::Limit)?;v.push(unit);
                    return self.allocate(Cell::Text(v));
                }
                Ok(Atom::Undefined)
            }
            Cell::Array(v)=>{
                if length{Ok(Atom::Number(v.len()as f64))}
                else{Ok(index.and_then(|n|v.get(n).copied()).unwrap_or(Atom::Undefined))}
            }
            Cell::Object(..)=>{
                if k.is_none(){return Err(Error::Unsupported);}
                let mut current=base;
                for _ in 0..HEAP_MAX{
                    if current==Atom::Null{return Ok(Atom::Undefined);}
                    let Atom::Ref(j)=current else{return Err(Error::Bytecode);};
                    let Cell::Object(v,p)=self.cell(j)?else{return Err(Error::Bytecode);};
                    if let Some((_,value))=v.iter().rev().find(|(a,_)|self.equal(*a,key)){return Ok(*value);}
                    current=*p;
                }
                Err(Error::Limit)
            }
            Cell::Promise(_)=>{
                let Some(k)=k else{return Err(Error::Unsupported);};
                let catch=k.iter().copied().eq("catch".encode_utf16());
                if catch||k.iter().copied().eq("then".encode_utf16()){
                    // Explicit bound-method subset; full ECMAScript receiver
                    // semantics and Promise.prototype are not implemented.
                    self.allocate(Cell::PromiseMethod(base,catch))
                }else{Ok(Atom::Undefined)}
            }
            Cell::Function(..)|Cell::PromiseMethod(..)=>Err(Error::Unsupported),Cell::Binding(_)=>Err(Error::Bytecode)
        }
    }
    fn set(&mut self,base:Atom,key:Atom,value:Atom)->Res<()>{
        if let Atom::Dom(i)=base{return self.dom_set(i,key,value);}
        let Atom::Ref(i)=base else{return Err(Error::Type);};
        let k=self.text(key);
        let index=match key{Atom::Number(n)=>number_index(n),_=>k.and_then(text_index)};
        let pos=match self.cell(i)?{
            Cell::Object(v,_)=>{
                let Some(k)=k else{return Err(Error::Unsupported);};
                if k.iter().copied().eq("__proto__".encode_utf16()){return Err(Error::Unsupported);}
                v.iter().rposition(|(a,_)|self.equal(*a,key))
            }
            Cell::Array(_)=>index,
            _=>return Err(Error::Type)
        };
        match self.heap.get_mut(i).and_then(|c|c.as_mut()).ok_or(Error::Bytecode)?{
            Cell::Object(v,_)=>{
                if let Some(n)=pos{v[n].1=value;}
                else{
                    if v.len()==COLLECTION_MAX{return Err(Error::Limit);}
                    v.try_reserve(1).map_err(|_|Error::Limit)?;v.push((key,value));
                }
            }
            Cell::Array(v)=>{
                let n=pos.ok_or(Error::Unsupported)?;
                if n<v.len(){v[n]=value;}
                else if n==v.len()&&n<COLLECTION_MAX{v.try_reserve(1).map_err(|_|Error::Limit)?;v.push(value);}
                else{return Err(Error::Limit);}
            }
            _=>return Err(Error::Type)
        }
        Ok(())
    }
    fn native_property(&self,n:Native,key:Atom)->Res<Atom>{
        let k=self.text(key).ok_or(Error::Unsupported)?;
        let eq=|s:&str|k.iter().copied().eq(s.encode_utf16());
        let method=match n{
            Native::Document if self.dom.is_none()=>return Err(Error::Unsupported),
            Native::Document if eq("body")=>return Ok(Atom::Dom(0)),
            Native::Document if eq("getElementById")=>Native::GetById,
            Native::Document if eq("querySelector")=>Native::QuerySelector,
            Native::Document if eq("createElement")=>Native::CreateElement,
            Native::Object if eq("prototype")=>return Ok(self.object_proto),
            Native::Object if eq("create")=>Native::Create,
            Native::Object if eq("getPrototypeOf")=>Native::GetPrototypeOf,
            Native::Object if eq("setPrototypeOf")=>Native::SetPrototypeOf,
            Native::Object if eq("hasOwn")=>Native::HasOwn,
            Native::Array if eq("isArray")=>Native::IsArray,
            Native::Math if eq("abs")=>Native::Abs,
            Native::Math if eq("min")=>Native::Min,
            Native::Math if eq("max")=>Native::Max,
            Native::Math if eq("PI")=>return Ok(Atom::Number(core::f64::consts::PI)),
            Native::Number if eq("isFinite")=>Native::IsFinite,
            Native::Number if eq("isNaN")=>Native::IsNaN,
            Native::Promise if eq("resolve")=>Native::Resolve,
            Native::Promise if eq("reject")=>Native::Reject,
            _=>return Ok(Atom::Undefined)
        };
        Ok(Atom::Native(method))
    }
    fn dom(&self)->Res<&Dom>{self.dom.as_ref().ok_or(Error::Unsupported)}
    fn dom_mut(&mut self)->Res<&mut Dom>{self.dom.as_mut().ok_or(Error::Unsupported)}
    fn dom_get(&mut self,i:usize,key:Atom)->Res<Atom>{
        let k=self.text(key).ok_or(Error::Unsupported)?;
        let n=self.dom()?.node(i)?;
        let field=if unit_eq(k,"id"){Field::Id}
            else if unit_eq(k,"className"){Field::Class}
            else if unit_eq(k,"title"){Field::Title}
            else if unit_eq(k,"textContent"){if i==0{return Err(Error::Unsupported);}Field::Text}
            else if unit_eq(k,"tagName"){let v=utf16(n.tag)?;return self.allocate(Cell::Text(v));}
            else if unit_eq(k,"appendChild"){return Ok(Atom::DomMethod(i,DomOp::Append));}
            else if unit_eq(k,"setAttribute"){return Ok(Atom::DomMethod(i,DomOp::SetAttr));}
            else if unit_eq(k,"getAttribute"){return Ok(Atom::DomMethod(i,DomOp::GetAttr));}
            else if unit_eq(k,"addEventListener"){return Ok(Atom::DomMethod(i,DomOp::Listen));}
            else{return Ok(Atom::Undefined);};
        let v=copy_units(n.field(field).unwrap_or(&[]))?;
        self.allocate(Cell::Text(v))
    }
    fn dom_set(&mut self,i:usize,key:Atom,value:Atom)->Res<()>{
        if i==0{return Err(Error::Unsupported);}
        let k=self.text(key).ok_or(Error::Unsupported)?;
        let f=if unit_eq(k,"textContent"){Field::Text}
            else if unit_eq(k,"id"){Field::Id}
            else if unit_eq(k,"className"){Field::Class}
            else if unit_eq(k,"title"){Field::Title}
            else{return Err(Error::Unsupported);};
        let v=copy_units(self.text(value).ok_or(Error::Unsupported)?)?;
        self.dom_mut()?.nodes.get_mut(i).ok_or(Error::Bytecode)?.write(f,v);Ok(())
    }
    fn dom_call(&mut self,i:usize,op:DomOp,args:&[Atom])->Res<Atom>{
        self.dom()?.node(i)?;
        let a=args.first().copied().unwrap_or(Atom::Undefined);
        let b=args.get(1).copied().unwrap_or(Atom::Undefined);
        match op{
            DomOp::Append=>{
                let Atom::Dom(child)=a else{return Err(Error::Type);};
                self.dom_mut()?.append(i,child)?;Ok(a)
            }
            DomOp::SetAttr=>{
                if i==0{return Err(Error::Unsupported);}
                let f=attr_field(self.text(a).ok_or(Error::Unsupported)?)?;
                let v=copy_units(self.text(b).ok_or(Error::Unsupported)?)?;
                self.dom_mut()?.nodes.get_mut(i).ok_or(Error::Bytecode)?.write(f,v);Ok(Atom::Undefined)
            }
            DomOp::GetAttr=>{
                let f=attr_field(self.text(a).ok_or(Error::Unsupported)?)?;
                let Some(v)=self.dom()?.node(i)?.field(f)else{return Ok(Atom::Null);};
                let v=copy_units(v)?;self.allocate(Cell::Text(v))
            }
            DomOp::Listen=>{
                if self.dom()?.node(i)?.tag!="BUTTON"||!self.text(a).is_some_and(|s|unit_eq(s,"click"))||!self.is_script_function(b){return Err(Error::Unsupported);}
                if self.listeners.iter().any(|&(target,f)|target==i&&f==b){return Ok(Atom::Undefined);}
                if self.listeners.len()>=LISTENER_MAX{return Err(Error::Limit);}
                self.listeners.push((i,b));Ok(Atom::Undefined)
            }
        }
    }
    fn ordinary(&self,a:Atom)->Res<usize>{
        let Atom::Ref(i)=a else{return Err(Error::Type);};
        if matches!(self.cell(i)?,Cell::Object(..)){Ok(i)}else{Err(Error::Unsupported)}
    }
    fn prototype(&self,a:Atom)->Res<Atom>{
        let Cell::Object(_,p)=self.cell(self.ordinary(a)?)?else{return Err(Error::Bytecode);};Ok(*p)
    }
    fn check_proto(&self,p:Atom)->Res<()>{
        if p!=Atom::Null{self.ordinary(p)?;}Ok(())
    }
    fn promise_index(&self,a:Atom)->Option<usize>{
        if let Atom::Ref(i)=a{if matches!(self.cell(i),Ok(Cell::Promise(_))){return Some(i);}}None
    }
    fn is_script_function(&self,a:Atom)->bool{
        matches!(a,Atom::Ref(i) if matches!(self.cell(i),Ok(Cell::Function(..))))
    }
    fn callback(&self,a:Atom)->Res<Atom>{
        if self.is_script_function(a){return Ok(a);}
        // Non-callables are ignored by then/catch. Native callable values
        // are not yet supported as reactions; fail rather than silently ignore.
        if matches!(a,Atom::DomMethod(..))||matches!(a,Atom::Native(n) if !n.is_namespace())||
           matches!(a,Atom::Ref(i) if matches!(self.cell(i),Ok(Cell::PromiseMethod(..)))){return Err(Error::Unsupported);}
        Ok(Atom::Undefined)
    }
    fn new_promise(&mut self)->Res<Atom>{
        self.allocate(Cell::Promise(PromiseState{settled:None,reactions:Vec::new()}))
    }
    fn enqueue(&mut self,j:Job)->Res<()>{
        if self.jobs.len()>=JOB_MAX||self.job_count>=JOB_TOTAL{return Err(Error::Limit);}
        self.jobs.push_back(j);self.job_count+=1;Ok(())
    }
    fn reaction_job(r:Reaction,rejected:bool,value:Atom)->Job{
        Job{callback:if rejected{r.err}else{r.ok},value,child:Some(r.child),rejected}
    }
    fn subscribe(&mut self,p:Atom,r:Reaction)->Res<()>{
        let i=self.promise_index(p).ok_or(Error::Type)?;
        let Cell::Promise(state)=self.cell(i)?else{return Err(Error::Bytecode);};
        if let Some((bad,v))=state.settled{return self.enqueue(Self::reaction_job(r,bad,v));}
        let Some(Some(Cell::Promise(state)))=self.heap.get_mut(i)else{return Err(Error::Bytecode);};
        if state.reactions.len()>=REACTION_MAX{return Err(Error::Limit);}
        state.reactions.try_reserve(1).map_err(|_|Error::Limit)?;state.reactions.push(r);Ok(())
    }
    fn reject_thenable(&self,value:Atom)->Res<()>{
        // A plain object may be fulfilled; arbitrary thenable assimilation
        // is not yet supported. Refuse objects declaring/inheriting 'then'.
        let mut current=value;
        for _ in 0..HEAP_MAX{
            let Atom::Ref(i)=current else{return Ok(());};
            let Cell::Object(v,p)=self.cell(i)?else{return Ok(());};
            if v.iter().any(|(k,_)|self.text(*k).is_some_and(|s|s.iter().copied().eq("then".encode_utf16()))){return Err(Error::Unsupported);}
            current=*p;
        }
        Err(Error::Limit)
    }
    fn settle(&mut self,p:Atom,bad:bool,value:Atom)->Res<()>{
        let i=self.promise_index(p).ok_or(Error::Type)?;
        let Cell::Promise(state)=self.cell(i)?else{return Err(Error::Bytecode);};
        if state.settled.is_some(){return Err(Error::Bytecode);}
        if !bad{
            // Adoption uses a forwarding reaction, not recursion. A direct
            // self-resolution is rejected; a full TypeError object is pending.
            if p==value{return self.settle(p,true,Atom::Undefined);}
            if self.promise_index(value).is_some(){
                return self.subscribe(value,Reaction{ok:Atom::Undefined,err:Atom::Undefined,child:p});
            }
            self.reject_thenable(value)?;
        }
        let Some(Some(Cell::Promise(state)))=self.heap.get_mut(i)else{return Err(Error::Bytecode);};
        state.settled=Some((bad,value));
        let reactions=core::mem::take(&mut state.reactions);
        for r in reactions{self.enqueue(Self::reaction_job(r,bad,value))?;}
        Ok(())
    }
    fn then(&mut self,p:Atom,catch:bool,args:&[Atom])->Res<Atom>{
        let a=args.first().copied().unwrap_or(Atom::Undefined);
        let b=args.get(1).copied().unwrap_or(Atom::Undefined);
        let (ok,err)=if catch{(Atom::Undefined,self.callback(a)?)}else{(self.callback(a)?,self.callback(b)?)};
        let child=self.new_promise()?;
        self.subscribe(p,Reaction{ok,err,child})?;Ok(child)
    }
    fn native_call(&mut self,n:Native,args:&[Atom])->Res<Atom>{
        use Native::*;
        let a=args.first().copied().unwrap_or(Atom::Undefined);
        let b=args.get(1).copied().unwrap_or(Atom::Undefined);
        match n{
            GetById|QuerySelector=>{
                let id=self.text(a).ok_or(Error::Unsupported)?;
                let id=if n==QuerySelector{
                    if id.first()!=Some(&35)||id.len()<2||id[1..].iter().any(|&c|!(c==45||c==95||(48..=57).contains(&c)||(65..=90).contains(&c)||(97..=122).contains(&c))){return Err(Error::Unsupported);}
                    &id[1..]
                }else{id};
                Ok(self.dom()?.by_id(id).map(Atom::Dom).unwrap_or(Atom::Null))
            }
            CreateElement=>{
                let tag=allowed_tag(self.text(a).ok_or(Error::Unsupported)?)?;
                Ok(Atom::Dom(self.dom_mut()?.create(tag)?))
            }
            Resolve|Reject=>{
                if n==Resolve&&self.promise_index(a).is_some(){return Ok(a);}
                let p=self.new_promise()?;self.settle(p,n==Reject,a)?;Ok(p)
            }
            QueueMicrotask=>{
                if !self.is_script_function(a){return Err(Error::Unsupported);}
                self.enqueue(Job{callback:a,value:Atom::Undefined,child:None,rejected:false})?;
                Ok(Atom::Undefined)
            }
            Create=>{
                if args.len()!=1{return Err(Error::Unsupported);}
                self.check_proto(a)?;self.allocate(Cell::Object(Vec::new(),a))
            }
            GetPrototypeOf=>self.prototype(a),
            SetPrototypeOf=>{
                let target=self.ordinary(a)?;self.check_proto(b)?;
                let old=self.prototype(a)?;
                // Object.prototype is immutable-prototype; an unchanged
                // prototype is allowed. Reject cycles before mutating.
                if a==self.object_proto&&old!=b{return Err(Error::Type);}
                let mut current=b;let mut done=false;
                for _ in 0..HEAP_MAX{
                    if current==a{return Err(Error::Type);}
                    if current==Atom::Null{done=true;break;}
                    current=self.prototype(current)?;
                }
                if !done{return Err(Error::Limit);}
                let Some(Some(Cell::Object(_,p)))=self.heap.get_mut(target)else{return Err(Error::Bytecode);};
                *p=b;Ok(a)
            }
            HasOwn=>{
                let i=self.ordinary(a)?;if self.text(b).is_none(){return Err(Error::Unsupported);}
                let Cell::Object(v,_)=self.cell(i)?else{return Err(Error::Bytecode);};
                Ok(Atom::Bool(v.iter().any(|(k,_)|self.equal(*k,b))))
            }
            IsArray=>Ok(Atom::Bool(matches!(a,Atom::Ref(i) if matches!(self.cell(i),Ok(Cell::Array(_)))))),
            IsFinite=>Ok(Atom::Bool(matches!(a,Atom::Number(v) if v.is_finite()))),
            IsNaN=>Ok(Atom::Bool(matches!(a,Atom::Number(v) if v.is_nan()))),
            Abs=>{let Atom::Number(v)=a else{return Err(Error::Unsupported);};Ok(Atom::Number(f64::from_bits(v.to_bits()&0x7fff_ffff_ffff_ffff)))}
            Min|Max=>{
                let mut out=if n==Min{f64::INFINITY}else{f64::NEG_INFINITY};
                for &a in args{
                    let Atom::Number(v)=a else{return Err(Error::Unsupported);};
                    if v.is_nan(){return Ok(Atom::Number(v));}
                    if (n==Min&&(v<out||(v==0.0&&out==0.0&&v.is_sign_negative())))||
                       (n==Max&&(v>out||(v==0.0&&out==0.0&&v.is_sign_positive()))){out=v;}
                }
                Ok(Atom::Number(out))
            }
            Object|Array|Math|Number|Promise|Document=>Err(Error::Unsupported)
        }
    }
    fn binding_ref(&self,i:usize)->Res<usize>{
        match self.vars.get(i){Some(Atom::Ref(n))=>Ok(*n),_=>Err(Error::Bytecode)}
    }
    fn load(&self,i:usize)->Res<Atom>{
        let Cell::Binding(v)=self.cell(self.binding_ref(i)?)?else{return Err(Error::Bytecode);};
        if *v==Atom::Uninitialized{Err(Error::Uninitialized)}else{Ok(*v)}
    }
    fn write(&mut self,i:usize,v:Atom,init:bool)->Res<()>{
        let i=self.binding_ref(i)?;
        let Some(Some(Cell::Binding(slot)))=self.heap.get_mut(i)else{return Err(Error::Bytecode);};
        if init!=(*slot==Atom::Uninitialized){return Err(if init{Error::Bytecode}else{Error::Uninitialized});}
        *slot=v;Ok(())
    }
    fn unwind_call(&mut self)->Res<CallFrame>{
        let frame=self.calls.pop().ok_or(Error::Bytecode)?;
        self.vars.copy_from_slice(&frame.saved);
        self.handlers.truncate(frame.handlers);
        self.completion=frame.completion;self.sp=frame.base;Ok(frame)
    }
    fn enter_call(&mut self,argc:usize,resume:usize,code_len:usize)->Res<usize>{
        if self.calls.len()>=CALL_MAX{return Err(Error::Limit);}
        let base=self.sp.checked_sub(argc+1).ok_or(Error::Bytecode)?;
        let Atom::Ref(i)=self.stack[base]else{return Err(Error::Type);};
        let Cell::Function(info,captured)=self.cell(i)?else{return Err(Error::Type);};
        let info=*info;
        if info.entry>=code_len||info.first>info.end||info.end>VAR_MAX||info.params>info.end-info.first{return Err(Error::Bytecode);}
        let mut next=[Atom::Uninitialized;VAR_MAX];
        for &(slot,a) in captured{*next.get_mut(slot).ok_or(Error::Bytecode)?=a;}
        let mut saved=Vec::new();saved.try_reserve_exact(VAR_MAX).map_err(|_|Error::Limit)?;
        saved.extend_from_slice(&self.vars);
        self.calls.push(CallFrame{resume,base,saved,completion:self.completion,handlers:self.handlers.len()});
        self.vars=next;
        // Keep arguments/callee rooted during binding allocation.
        for n in 0..info.params{
            let a=if n<argc{self.stack[base+1+n]}else{Atom::Undefined};
            let binding=self.allocate(Cell::Binding(a))?;self.vars[info.first+n]=binding;
        }
        self.sp=base;self.completion=Atom::Undefined;Ok(info.entry)
    }
    fn finish_job(&mut self,bad:bool,value:Atom)->Res<()>{
        let j=self.active_job.take().ok_or(Error::Bytecode)?;
        if let Some(child)=j.child{self.settle(child,bad,value)}
        else if bad{Err(Error::Thrown)}else{Ok(())}
    }
    fn new(dom:Option<Dom>,click:Option<usize>)->Res<Self>{
        let mut heap=Vec::new();heap.try_reserve_exact(HEAP_MAX).map_err(|_|Error::Limit)?;
        heap.resize_with(HEAP_MAX,||None);
        let mut calls=Vec::new();calls.try_reserve_exact(CALL_MAX).map_err(|_|Error::Limit)?;
        let mut handlers=Vec::new();handlers.try_reserve_exact(HANDLER_MAX).map_err(|_|Error::Limit)?;
        let mut jobs=VecDeque::new();jobs.try_reserve_exact(JOB_MAX).map_err(|_|Error::Limit)?;
        let mut listeners=Vec::new();listeners.try_reserve_exact(LISTENER_MAX).map_err(|_|Error::Limit)?;
        if let Some(i)=click{
            let n=dom.as_ref().ok_or(Error::Unsupported)?.node(i)?;
            if !n.attached||n.tag!="BUTTON"{return Err(Error::Unsupported);}
        }
        let mut m=Self{vars:[Atom::Uninitialized;VAR_MAX],stack:[Atom::Undefined;STACK_MAX],sp:0,completion:Atom::Undefined,heap,calls,handlers,object_proto:Atom::Null,jobs,job_count:0,active_job:None,dom,listeners,click};
        m.object_proto=m.allocate(Cell::Object(Vec::new(),Atom::Null))?;
        Ok(m)
    }
    fn run(code:&[Op<'_>],fuel:u32,probe:Option<usize>,dom:Option<Dom>,click:Option<usize>)->Res<(Value,Option<Dom>)>{
        let mut m=Self::new(dom,click)?;
        let v=m.execute(code,0,fuel,probe)?;
        Ok((v,m.dom))
    }
    fn execute(&mut self,code:&[Op<'_>],pc:usize,fuel:u32,probe:Option<usize>)->Res<Value>{
        self.execute_controlled(code,pc,fuel,probe,&mut ||false)
    }
    fn execute_controlled(&mut self,code:&[Op<'_>],mut pc:usize,mut fuel:u32,probe:Option<usize>,cancel:&mut dyn FnMut()->bool)->Res<Value>{
        let m=self;
        let mut until_poll=0u8;
        loop{
            if until_poll==0{
                if cancel(){return Err(Error::Cancelled);}
                until_poll=64;
            }
            until_poll-=1;
            if fuel==0{return Err(Error::Fuel);}fuel-=1;
            let op=*code.get(pc).ok_or(Error::Bytecode)?;pc+=1;
            match op{
                Op::Push(v)=>m.push(v)?,
                Op::Text(raw)=>{let v=m.allocate(Cell::Text(decode(raw)?))?;m.push(v)?;}
                Op::Load(i)=>{let v=m.load(i)?;m.push(v)?;}
                Op::Reset(i)=>{
                    *m.vars.get_mut(i).ok_or(Error::Bytecode)?=Atom::Uninitialized;
                    let a=m.allocate(Cell::Binding(Atom::Uninitialized))?;m.vars[i]=a;
                }
                Op::Forget(i)=>{*m.vars.get_mut(i).ok_or(Error::Bytecode)?=Atom::Uninitialized;}
                Op::Init(i)=>{let v=m.pop()?;m.write(i,v,true)?;}
                Op::Store(i)=>{let v=m.pop()?;m.write(i,v,false)?;}
                Op::Complete=>m.completion=m.pop()?,
                Op::Clear=>m.completion=Atom::Undefined,
                Op::Dup=>{let v=m.pop()?;m.push(v)?;m.push(v)?;}
                Op::Drop=>{m.pop()?;}
                Op::Array(n)=>{
                    let start=m.sp.checked_sub(n).ok_or(Error::Bytecode)?;
                    let mut v=Vec::new();v.try_reserve_exact(n).map_err(|_|Error::Limit)?;v.extend_from_slice(&m.stack[start..m.sp]);
                    m.sp=start;let a=m.allocate(Cell::Array(v))?;m.push(a)?;
                }
                Op::Object(n)=>{
                    let start=m.sp.checked_sub(n.checked_mul(2).ok_or(Error::Bytecode)?).ok_or(Error::Bytecode)?;
                    let mut v=Vec::new();v.try_reserve_exact(n).map_err(|_|Error::Limit)?;
                    for pair in m.stack[start..m.sp].chunks_exact(2){v.push((pair[0],pair[1]));}
                    m.sp=start;let a=m.allocate(Cell::Object(v,m.object_proto))?;m.push(a)?;
                }
                Op::Get=>{let key=m.pop()?;let base=m.pop()?;let a=m.get(base,key)?;m.push(a)?;}
                Op::Set=>{let value=m.pop()?;let key=m.pop()?;let base=m.pop()?;m.set(base,key,value)?;m.push(value)?;}
                Op::Function(info)=>{
                    let mut captured=Vec::new();
                    captured.try_reserve_exact(info.capture.count_ones()as usize).map_err(|_|Error::Limit)?;
                    for i in 0..VAR_MAX{if info.capture&(1u64<<i)!=0{captured.push((i,m.vars[i]));}}
                    let a=m.allocate(Cell::Function(info,captured))?;m.push(a)?;
                }
                Op::Call(argc)=>{
                    let base=m.sp.checked_sub(argc+1).ok_or(Error::Bytecode)?;
                    if let Atom::DomMethod(i,method)=m.stack[base]{
                        if argc>ARG_MAX{return Err(Error::Bytecode);}
                        let mut args=[Atom::Undefined;ARG_MAX];
                        args[..argc].copy_from_slice(&m.stack[base+1..m.sp]);
                        let value=m.dom_call(i,method,&args[..argc])?;
                        m.sp=base;m.push(value)?;continue;
                    }
                    if let Atom::Native(n)=m.stack[base]{
                        // Keep operands rooted on the VM stack during any allocation.
                        if argc>ARG_MAX{return Err(Error::Bytecode);}
                        let mut args=[Atom::Undefined;ARG_MAX];
                        args[..argc].copy_from_slice(&m.stack[base+1..m.sp]);
                        let value=m.native_call(n,&args[..argc])?;
                        m.sp=base;m.push(value)?;continue;
                    }
                    if let Atom::Ref(i)=m.stack[base]{
                        if let Cell::PromiseMethod(p,catch)=m.cell(i)?{
                            let (p,catch)=(*p,*catch);
                            if argc>ARG_MAX{return Err(Error::Bytecode);}
                            let mut args=[Atom::Undefined;ARG_MAX];
                            args[..argc].copy_from_slice(&m.stack[base+1..m.sp]);
                            let value=m.then(p,catch,&args[..argc])?;
                            m.sp=base;m.push(value)?;continue;
                        }
                    }
                    pc=m.enter_call(argc,pc,code.len())?;
                }
                Op::Return=>{
                    let value=m.pop()?;
                    if m.calls.last().ok_or(Error::Bytecode)?.base!=m.sp{return Err(Error::Bytecode);}
                    let frame=m.unwind_call()?;pc=frame.resume;
                    if m.calls.is_empty()&&m.active_job.is_some(){m.finish_job(false,value)?;}
                    else{m.push(value)?;}
                }
                Op::Try(target)=>{
                    if m.handlers.len()>=HANDLER_MAX{return Err(Error::Limit);}
                    let mut vars=Vec::new();vars.try_reserve_exact(VAR_MAX).map_err(|_|Error::Limit)?;
                    vars.extend_from_slice(&m.vars);
                    m.handlers.push(Handler{target,depth:m.calls.len(),base:m.sp,vars,completion:m.completion});
                }
                Op::EndTry=>{
                    let h=m.handlers.pop().ok_or(Error::Bytecode)?;
                    if h.depth!=m.calls.len(){return Err(Error::Bytecode);}
                }
                Op::Throw=>{
                    let value=m.pop()?;
                    let Some(h)=m.handlers.pop()else{
                        if m.active_job.is_none(){return Err(Error::Thrown);}
                        while !m.calls.is_empty(){pc=m.unwind_call()?.resume;}
                        m.finish_job(true,value)?;continue;
                    };
                    while m.calls.len()>h.depth{m.unwind_call()?;}
                    if h.target>=code.len()||h.depth!=m.calls.len(){return Err(Error::Bytecode);}
                    m.vars.copy_from_slice(&h.vars);m.sp=h.base;m.completion=h.completion;
                    pc=h.target;m.push(value)?;
                }
                Op::Jump(t)=>{if t>=code.len(){return Err(Error::Bytecode);}pc=t;}
                Op::JumpFalse(t)|Op::JumpTrue(t)=>{
                    let a=m.pop()?;let v=m.truth(a)?;
                    if v==matches!(op,Op::JumpTrue(_)){if t>=code.len(){return Err(Error::Bytecode);}pc=t;}
                }
                Op::Halt=>{
                    if m.sp!=0||!m.calls.is_empty()||!m.handlers.is_empty()||m.active_job.is_some(){return Err(Error::Bytecode);}
                    if let Some(j)=m.jobs.pop_front(){
                        m.active_job=Some(j);
                        // A microtask checkpoint executes one FIFO job at a
                        // time with the same instruction budget as the script.
                        pc-=1;
                        if j.callback==Atom::Undefined{m.finish_job(j.rejected,j.value)?;}
                        else{
                            m.push(j.callback)?;
                            let argc=if j.child.is_some(){m.push(j.value)?;1}else{0};
                            pc=m.enter_call(argc,pc,code.len())?;
                        }
                    }else if let Some(target)=m.click.take(){
                        // Only a trusted caller may supply one simulated click.
                        // Snapshot the listener list, enqueue in registration
                        // order, then drain the bounded callback queue.
                        for i in 0..m.listeners.len(){
                            let (id,callback)=m.listeners[i];
                            if id==target{m.enqueue(Job{callback,value:Atom::Undefined,child:None,rejected:false})?;}
                        }
                        pc-=1;
                    }else{
                        if cancel(){return Err(Error::Cancelled);}
                        let value=if let Some(i)=probe{m.load(i)?}else{m.completion};
                        return m.result(value);
                    }
                }
                Op::Neg=>{let Atom::Number(x)=m.pop()?else{return Err(Error::Type);};m.push(Atom::Number(-x))?;}
                Op::Not=>{let x=m.pop()?;let v=m.truth(x)?;m.push(Atom::Bool(!v))?;}
                Op::Eq|Op::Ne=>{
                    let b=m.pop()?;let a=m.pop()?;let equal=m.equal(a,b);
                    m.push(Atom::Bool(if matches!(op,Op::Eq){equal}else{!equal}))?;
                }
                Op::Add|Op::Sub|Op::Mul|Op::Div|Op::Mod|Op::Lt|Op::Le|Op::Gt|Op::Ge=>{
                    let b=m.pop()?;let a=m.pop()?;
                    if matches!(op,Op::Add){
                        if let (Some(x),Some(y))=(m.text(a),m.text(b)){
                            let n=x.len().checked_add(y.len()).ok_or(Error::Limit)?;
                            if n>STRING_MAX{return Err(Error::Limit);}
                            let mut v=Vec::new();v.try_reserve_exact(n).map_err(|_|Error::Limit)?;
                            v.extend_from_slice(x);v.extend_from_slice(y);
                            let a=m.allocate(Cell::Text(v))?;m.push(a)?;continue;
                        }
                    }
                    let (Atom::Number(a),Atom::Number(b))=(a,b)else{return Err(Error::Type);};
                    let v=match op{
                        Op::Add=>Atom::Number(a+b),Op::Sub=>Atom::Number(a-b),
                        Op::Mul=>Atom::Number(a*b),Op::Div=>Atom::Number(a/b),
                        Op::Mod=>return Err(Error::Unsupported),
                        Op::Lt=>Atom::Bool(a<b),Op::Le=>Atom::Bool(a<=b),
                        Op::Gt=>Atom::Bool(a>b),Op::Ge=>Atom::Bool(a>=b),
                        _=>return Err(Error::Bytecode)
                    };m.push(v)?;
                }
            }
        }
    }
}
pub fn evaluate(source:&str,fuel:u32)->Res<Value>{
    evaluate_controlled(source,fuel,&mut ||false)
}
// A host/worker-controlled cancellation flag is never exposed to script code.
// Lexing and compilation remain bounded by SOURCE_MAX/TOKEN_MAX/CODE_MAX.
pub fn evaluate_controlled(source:&str,fuel:u32,cancel:&mut dyn FnMut()->bool)->Res<Value>{
    if cancel(){return Err(Error::Cancelled);}
    let (code,probe)=Compiler::new(lex(source)?)?.compile(None)?;
    let mut machine=Machine::new(None,None)?;
    machine.execute_controlled(&code,0,fuel.min(FUEL_MAX),probe,cancel)
}
// Ownership is transactional: on any error the snapshot is dropped, and
// the caller receives no mutations. Only fixed qualification fixtures use
// this entry point today; the desktop browser does not call it on websites.
pub fn evaluate_dom(source:&str,fuel:u32,dom:Dom,click:Option<usize>)->Res<(Value,Dom)>{
    let (code,probe)=Compiler::new(lex(source)?)?.compile(None)?;
    let (value,dom)=Machine::run(&code,fuel.min(FUEL_MAX),probe,Some(dom),click)?;
    Ok((value,dom.ok_or(Error::Bytecode)?))
}
// Retain a single compiled, trusted static script and its own VM/DOM.
// An event resumes at the final Halt checkpoint, never at script entry.
// No public website source, desktop integration or host capabilities yet.
pub struct TrustedSession{code:Vec<Op<'static>>,machine:Option<Machine>}
impl TrustedSession{
    pub fn start(source:&'static str,fuel:u32,dom:Dom)->Res<Self>{
        let (code,probe)=Compiler::new(lex(source)?)?.compile(None)?;
        let mut machine=Machine::new(Some(dom),None)?;
        machine.execute(&code,0,fuel.min(FUEL_MAX),probe)?;
        Ok(Self{code,machine:Some(machine)})
    }
    pub fn dom(&self)->Option<&Dom>{self.machine.as_ref()?.dom.as_ref()}
    pub fn click(&mut self,target:usize,fuel:u32)->Res<()>{
        self.click_controlled(target,fuel,&mut ||false)
    }
    pub fn click_controlled(&mut self,target:usize,fuel:u32,cancel:&mut dyn FnMut()->bool)->Res<()>{
        // Any execution error discards this realm: partial changes must never
        // be presented as a successful event or reused by a later callback.
        let mut machine=self.machine.take().ok_or(Error::Unsupported)?;
        let node=machine.dom()?.node(target)?;
        if !node.attached||node.tag!="BUTTON"{return Err(Error::Unsupported);}
        let checkpoint=self.code.len().checked_sub(1).ok_or(Error::Bytecode)?;
        if !matches!(self.code.get(checkpoint),Some(Op::Halt)){return Err(Error::Bytecode);}
        machine.job_count=0;
        machine.click=Some(target);
        machine.execute_controlled(&self.code,checkpoint,fuel.min(FUEL_MAX),None,cancel)?;
        self.machine=Some(machine);
        Ok(())
    }
}
// Future worker wire boundary, version 1. This parser is deliberately not
// connected to runtime IPC or public website input in this build.
// All integers little-endian, no pointers, no capability-bearing fields.
// Header: magic H5JS, version u8, operation u8, reserved u16, request id u32,
// instruction budget u32, UTF-8 source length u32, exact source bytes.
const WIRE_HEADER:usize=20;
struct WorkerRequest<'a>{id:u32,fuel:u32,source:&'a str}
fn wire_u32(b:&[u8],at:usize)->Res<u32>{
    let v=b.get(at..at+4).ok_or(Error::Bytecode)?;
    Ok(u32::from_le_bytes(v.try_into().map_err(|_|Error::Bytecode)?))
}
fn parse_worker_request(b:&[u8])->Res<WorkerRequest<'_>>{parse_worker_request_kind(b,1)}
fn parse_worker_request_kind(b:&[u8],kind:u8)->Res<WorkerRequest<'_>>{
    if b.len()<WIRE_HEADER||b.len()>WIRE_HEADER+SOURCE_MAX{return Err(Error::Limit);}
    if &b[..4]!=b"H5JS"||b[4]!=1||b[5]!=kind||b[6]!=0||b[7]!=0{return Err(Error::Unsupported);}
    let id=wire_u32(b,8)?;let fuel=wire_u32(b,12)?;let len=wire_u32(b,16)? as usize;
    if id==0||fuel==0||fuel>FUEL_MAX||len==0||len>SOURCE_MAX{return Err(Error::Limit);}
    if b.len()!=WIRE_HEADER+len{return Err(Error::Bytecode);}
    let source=core::str::from_utf8(&b[WIRE_HEADER..]).map_err(|_|Error::Syntax)?;
    Ok(WorkerRequest{id,fuel,source})
}
// Only trusted test callers use this adapter. Scalar results can cross a
// future broker boundary; live heap/DOM references cannot.
fn worker_fixture_eval(b:&[u8],cancel:&mut dyn FnMut()->bool)->Res<(u32,Value)>{
    let req=parse_worker_request(b)?;
    let value=evaluate_controlled(req.source,req.fuel,cancel)?;
    match value{
        Value::Undefined|Value::Null|Value::Number(_)|Value::Bool(_)|Value::Text(_)=>Ok((req.id,value)),
        _=>Err(Error::Unsupported)
    }
}
// Operation 2 executes the same Rust engine in the native worker fixture.
// Only finite numeric results cross this initial ABI; no handles or host calls.
pub fn worker_execute_numeric(b:&[u8],cancel:&mut dyn FnMut()->bool)->Res<(u32,u64)>{
    let req=parse_worker_request_kind(b,2)?;
    match evaluate_controlled(req.source,req.fuel,cancel)?{
        Value::Number(n) if n.is_finite()=>Ok((req.id,n.to_bits())),
        _=>Err(Error::Unsupported)
    }
}
// Operation 3: tagged scalar payload, bounded and independent of the VM.
// UTF-16 code units are preserved exactly, including lone surrogates.
// 0 undefined, 1 null, 2 boolean, 3 finite f64 LE, 4 UTF-16 LE.
pub const WORKER_SCALAR_CAP:usize=1+STRING_MAX*2;
pub fn worker_execute_scalar(b:&[u8],out:&mut [u8],cancel:&mut dyn FnMut()->bool)->Res<usize>{
    let req=parse_worker_request_kind(b,3)?;
    let value=evaluate_controlled(req.source,req.fuel,cancel)?;
    let (tag,n)=match &value{
        Value::Undefined=>(0,1),Value::Null=>(1,1),Value::Bool(_)=>(2,2),
        Value::Number(v) if v.is_finite()=>(3,9),
        Value::Text(v) if v.len()<=STRING_MAX=>(4,1+2*v.len()),
        _=>return Err(Error::Unsupported),
    };
    if n>out.len(){return Err(Error::Limit);}
    out[0]=tag;
    match value{
        Value::Bool(v)=>out[1]=u8::from(v),
        Value::Number(v)=>out[1..9].copy_from_slice(&v.to_bits().to_le_bytes()),
        Value::Text(v)=>for (dst,unit) in out[1..n].chunks_exact_mut(2).zip(v){dst.copy_from_slice(&unit.to_le_bytes());},
        _=>{}
    }
    Ok(n)
}
// Operation 4: bounded flat DOM snapshot, with optional click.
// Request: common header, UTF-8 source, click u16 (0=no event), snapshot.
// Snapshot: count u16, reserved u16=0, then attached elements in order.
// Each record: tag u8 (1=P,2=DIV,3=SPAN,4=H1,5=BUTTON), reserved u8,
// id/class/title/text each prefixed by UTF-16 unit count u16;
// 0xffff denotes absent optional attribute; text must always be present.
pub const WORKER_DOM_CAP:usize=16384;
pub const WORKER_DOM_REQUEST_CAP:usize=WIRE_HEADER+SOURCE_MAX+2+WORKER_DOM_CAP;
fn read16(b:&[u8],pos:&mut usize)->Res<u16>{
    let end=pos.checked_add(2).ok_or(Error::Limit)?;
    let value=u16::from_le_bytes(b.get(*pos..end).ok_or(Error::Bytecode)?.try_into().map_err(|_|Error::Bytecode)?);
    *pos=end;Ok(value)
}
fn read_dom_field(b:&[u8],pos:&mut usize,optional:bool)->Res<Option<Vec<u16>>>{
    let n=read16(b,pos)?;
    if n==u16::MAX{return if optional{Ok(None)}else{Err(Error::Bytecode)};}
    let n=n as usize;if n>STRING_MAX{return Err(Error::Limit);}
    let end=pos.checked_add(n*2).ok_or(Error::Limit)?;
    let bytes=b.get(*pos..end).ok_or(Error::Bytecode)?;
    let mut v=Vec::new();v.try_reserve_exact(n).map_err(|_|Error::Limit)?;
    for pair in bytes.chunks_exact(2){v.push(u16::from_le_bytes([pair[0],pair[1]]));}
    *pos=end;Ok(Some(v))
}
fn dom_tag(n:u8)->Res<&'static str>{match n{1=>Ok("P"),2=>Ok("DIV"),3=>Ok("SPAN"),4=>Ok("H1"),5=>Ok("BUTTON"),_=>Err(Error::Unsupported)}}
fn dom_tag_code(tag:&str)->Res<u8>{match tag{"P"=>Ok(1),"DIV"=>Ok(2),"SPAN"=>Ok(3),"H1"=>Ok(4),"BUTTON"=>Ok(5),_=>Err(Error::Unsupported)}}
pub fn decode_worker_dom(b:&[u8])->Res<Dom>{
    if b.len()>WORKER_DOM_CAP{return Err(Error::Limit);}
    let mut pos=0;let count=read16(b,&mut pos)? as usize;
    if count>=DOM_MAX||read16(b,&mut pos)?!=0{return Err(Error::Limit);}
    let mut dom=Dom::new()?;
    for _ in 0..count{
        let tag=dom_tag(*b.get(pos).ok_or(Error::Bytecode)?)?;
        if b.get(pos+1)!=Some(&0){return Err(Error::Bytecode);}pos+=2;
        let id=read_dom_field(b,&mut pos,true)?;
        let class=read_dom_field(b,&mut pos,true)?;
        let title=read_dom_field(b,&mut pos,true)?;
        let text=read_dom_field(b,&mut pos,false)?.ok_or(Error::Bytecode)?;
        let i=dom.create(tag)?;
        let node=&mut dom.nodes[i];node.id=id;node.class=class;node.title=title;node.text=text;
        dom.append(0,i)?;
    }
    if pos!=b.len(){return Err(Error::Bytecode);}
    Ok(dom)
}
fn write_dom_field(out:&mut [u8],pos:&mut usize,v:Option<&[u16]>){
    let n=v.map_or(u16::MAX,|s|s.len()as u16);
    out[*pos..*pos+2].copy_from_slice(&n.to_le_bytes());*pos+=2;
    if let Some(s)=v{for &u in s{out[*pos..*pos+2].copy_from_slice(&u.to_le_bytes());*pos+=2;}}
}
pub fn encode_worker_dom(dom:&Dom,out:&mut [u8])->Res<usize>{
    // Body changes are not represented in this flat protocol. Fail closed
    // instead of silently discarding a mutation of the body itself.
    let body=dom.node(0)?;
    if !body.text.is_empty()||body.id.is_some()||body.class.is_some()||body.title.is_some(){return Err(Error::Unsupported);}
    let mut size=4;
    for &i in dom.order(){
        let n=dom.node(i)?;dom_tag_code(n.tag)?;
        size+=10;
        for f in [Field::Id,Field::Class,Field::Title,Field::Text]{
            if let Some(v)=n.field(f){if v.len()>STRING_MAX{return Err(Error::Limit);}size+=2*v.len();}
        }
    }
    if size>WORKER_DOM_CAP||size>out.len(){return Err(Error::Limit);}
    out[..2].copy_from_slice(&(dom.order().len()as u16).to_le_bytes());out[2..4].fill(0);
    let mut pos=4;
    for &i in dom.order(){
        let n=dom.node(i)?;out[pos]=dom_tag_code(n.tag)?;out[pos+1]=0;pos+=2;
        for f in [Field::Id,Field::Class,Field::Title,Field::Text]{write_dom_field(out,&mut pos,n.field(f));}
    }
    Ok(pos)
}
pub fn worker_execute_dom(b:&[u8],out:&mut [u8],cancel:&mut dyn FnMut()->bool)->Res<usize>{
    if b.len()<WIRE_HEADER+2+4||b.len()>WORKER_DOM_REQUEST_CAP{return Err(Error::Limit);}
    if &b[..4]!=b"H5JS"||b[4..8]!=[1,4,0,0]||wire_u32(b,8)?==0{return Err(Error::Unsupported);}
    let fuel=wire_u32(b,12)?;let n=wire_u32(b,16)? as usize;
    if n==0||n>SOURCE_MAX||fuel==0||fuel>FUEL_MAX{return Err(Error::Limit);}
    let end=WIRE_HEADER+n;
    let source=core::str::from_utf8(b.get(WIRE_HEADER..end).ok_or(Error::Bytecode)?).map_err(|_|Error::Syntax)?;
    let mut pos=end;let click=read16(b,&mut pos)? as usize;
    let dom=decode_worker_dom(b.get(pos..).ok_or(Error::Bytecode)?)?;
    if cancel(){return Err(Error::Cancelled);}
    let (code,probe)=Compiler::new(lex(source)?)?.compile(None)?;
    let mut vm=Machine::new(Some(dom),if click==0{None}else{Some(click)})?;
    vm.execute_controlled(&code,0,fuel,probe,cancel)?;
    encode_worker_dom(vm.dom.as_ref().ok_or(Error::Bytecode)?,out)
}
// Operations 5/6 retain a trusted, compiled-in document script in a
// dedicated process. Source is not accepted over this persistent ABI yet.
pub const DEMO_SOURCE:&str="let s=document.getElementById('status'); let b=document.getElementById('go'); let count=0; Promise.resolve('Ready - 0 clicks').then(v=>{s.textContent=v;}); b.addEventListener('click',()=>{count=count+1; if(count===1){s.textContent='1 click';}else{if(count===2){s.textContent='2 clicks';}else{if(count===3){s.textContent='3 clicks';}else{s.textContent='4 or more clicks';}}}}); let n=document.createElement('p'); n.textContent='Hi5Script added once'; document.body.appendChild(n);";
fn session_header(b:&[u8],kind:u8)->Res<(u32,u32)>{
    if b.len()<WIRE_HEADER||b.len()>WIRE_HEADER+WORKER_DOM_CAP{return Err(Error::Limit);}
    if &b[..4]!=b"H5JS"||b[4..8]!=[1,kind,0,0]||wire_u32(b,16)?!=0{return Err(Error::Unsupported);}
    let id=wire_u32(b,8)?;let fuel=wire_u32(b,12)?;
    if id==0||fuel==0||fuel>FUEL_MAX{return Err(Error::Limit);}
    Ok((id,fuel))
}
pub struct WorkerDomSession{realm:TrustedSession,last_id:u32,events:u8}
impl WorkerDomSession{
    pub fn start(b:&[u8],out:&mut [u8])->Res<(Self,usize)>{
        let (id,fuel)=session_header(b,5)?;
        let dom=decode_worker_dom(&b[WIRE_HEADER..])?;
        // Only the known local demo's two original elements may be seeded.
        if dom.order().len()!=2||dom.tag(1)!=Some("P")||dom.tag(2)!=Some("BUTTON")||
           !dom.id(1).is_some_and(|v|unit_eq(v,"status"))||
           !dom.id(2).is_some_and(|v|unit_eq(v,"go")){return Err(Error::Unsupported);}
        let realm=TrustedSession::start(DEMO_SOURCE,fuel,dom)?;
        let n=encode_worker_dom(realm.dom().ok_or(Error::Bytecode)?,out)?;
        Ok((Self{realm,last_id:id,events:0},n))
    }
    // Consume the session so a failed event, stale ID, or oversized reply
    // can never leave a partially mutated persistent realm available.
    pub fn click(mut self,b:&[u8],out:&mut [u8],cancel:&mut dyn FnMut()->bool)->Res<(Self,usize)>{
        let (id,fuel)=session_header(b,6)?;
        if id<=self.last_id||self.events>=64||b.len()!=WIRE_HEADER+2{return Err(Error::Limit);}
        let mut pos=WIRE_HEADER;let index=read16(b,&mut pos)? as usize;
        // Wire indices are 1-based attached document order, never pointers.
        let target=*self.realm.dom().ok_or(Error::Bytecode)?.order().get(index.checked_sub(1).ok_or(Error::Unsupported)?).ok_or(Error::Unsupported)?;
        self.realm.click_controlled(target,fuel,cancel)?;
        let n=encode_worker_dom(self.realm.dom().ok_or(Error::Bytecode)?,out)?;
        self.last_id=id;self.events+=1;Ok((self,n))
    }
}
fn persistent_wire_test()->Res<bool>{
    let mut dom=Dom::new()?;dom.seed("p","status","Before")?;dom.seed("button","go","Go")?;
    let mut snapshot=[0u8;128];let n=encode_worker_dom(&dom,&mut snapshot)?;
    let mut start=Vec::new();start.extend_from_slice(b"H5JS");start.extend_from_slice(&[1,5,0,0]);start.extend_from_slice(&1u32.to_le_bytes());start.extend_from_slice(&5000u32.to_le_bytes());start.extend_from_slice(&0u32.to_le_bytes());start.extend_from_slice(&snapshot[..n]);
    let mut out=[0u8;256];
    let (mut realm,n)=WorkerDomSession::start(&start,&mut out)?;
    let ready=decode_worker_dom(&out[..n])?;
    if !ready.text(1).is_some_and(|v|unit_eq(v,"Ready - 0 clicks")){return Ok(false);}
    let (other,_)=WorkerDomSession::start(&start,&mut out)?;
    let mut click=[0u8;22];click[..4].copy_from_slice(b"H5JS");click[4..8].copy_from_slice(&[1,6,0,0]);click[12..16].copy_from_slice(&5000u32.to_le_bytes());click[20..].copy_from_slice(&2u16.to_le_bytes());
    for (index,want) in ["1 click","2 clicks","3 clicks","4 or more clicks"].iter().enumerate(){
        click[8..12].copy_from_slice(&(index as u32+2).to_le_bytes());
        let (next,n)=realm.click(&click,&mut out,&mut ||false)?;realm=next;
        let d=decode_worker_dom(&out[..n])?;
        if d.order().len()!=3||!d.text(1).is_some_and(|v|unit_eq(v,want))||!d.text(3).is_some_and(|v|unit_eq(v,"Hi5Script added once")){return Ok(false);}
    }
    if !matches!(realm.click(&click,&mut out,&mut ||false),Err(Error::Limit)){return Ok(false);}
    click[8..12].copy_from_slice(&2u32.to_le_bytes());
    let (other,n)=other.click(&click,&mut out,&mut ||false)?;
    let d=decode_worker_dom(&out[..n])?;
    if !d.text(1).is_some_and(|v|unit_eq(v,"1 click")){return Ok(false);}
    click[8..12].copy_from_slice(&3u32.to_le_bytes());
    Ok(matches!(other.click(&click,&mut out,&mut ||true),Err(Error::Cancelled)))
}
fn dom_wire_test()->Res<bool>{
    let mut dom=Dom::new()?;dom.seed("p","status","Before")?;dom.seed("button","go","Go")?;
    let mut input=[0u8;128];let n=encode_worker_dom(&dom,&mut input)?;
    let copy=decode_worker_dom(&input[..n])?;
    if copy.order().len()!=2||!copy.text(1).is_some_and(|t|unit_eq(t,"Before")){return Ok(false);}
    for k in 0..n{if decode_worker_dom(&input[..k]).is_ok(){return Ok(false);}}
    let source="let s=document.getElementById('status'); Promise.resolve('Ready').then(v=>{s.textContent=v;}); document.getElementById('go').addEventListener('click',()=>{s.textContent='Clicked';}); let p=document.createElement('p'); p.className='message'; p.textContent='Added'; document.body.appendChild(p);";
    let mut req=Vec::new();req.extend_from_slice(b"H5JS");req.extend_from_slice(&[1,4,0,0]);req.extend_from_slice(&7u32.to_le_bytes());req.extend_from_slice(&5000u32.to_le_bytes());req.extend_from_slice(&(source.len()as u32).to_le_bytes());req.extend_from_slice(source.as_bytes());req.extend_from_slice(&0u16.to_le_bytes());req.extend_from_slice(&input[..n]);
    let mut out=[0xa5;256];let used=worker_execute_dom(&req,&mut out,&mut ||false)?;
    let result=decode_worker_dom(&out[..used])?;
    if result.order().len()!=3||!result.text(1).is_some_and(|t|unit_eq(t,"Ready"))||!result.text(3).is_some_and(|t|unit_eq(t,"Added"))||out[used]!=0xa5{return Ok(false);}
    let mut short=[0xa5;4];
    if worker_execute_dom(&req,&mut short,&mut ||false)!=Err(Error::Limit)||short!=[0xa5;4]{return Ok(false);}
    if worker_execute_dom(&req,&mut short,&mut ||true)!=Err(Error::Cancelled){return Ok(false);}
    let pos=WIRE_HEADER+source.len()+2;req[pos+4]=99;
    if worker_execute_dom(&req,&mut out,&mut ||false)!=Err(Error::Unsupported){return Ok(false);}
    Ok(true)
}
fn scalar_wire_test()->bool{
    let cases:[(&str,&[u8]);6]=[
        ("undefined;",&[0]),("null;",&[1]),("false;",&[2,0]),("true;",&[2,1]),
        ("42;",&[3,0,0,0,0,0,0,69,64]),("'A\\u0042';",&[4,65,0,66,0]),
    ];
    for (src,want) in cases{
        let mut req=Vec::new();req.extend_from_slice(b"H5JS");req.extend_from_slice(&[1,3,0,0]);
        req.extend_from_slice(&7u32.to_le_bytes());req.extend_from_slice(&500u32.to_le_bytes());
        req.extend_from_slice(&(src.len()as u32).to_le_bytes());req.extend_from_slice(src.as_bytes());
        let mut out=[0xa5;16];
        if worker_execute_scalar(&req,&mut out,&mut ||false)!=Ok(want.len())||&out[..want.len()]!=want||out[want.len()]!=0xa5{return false;}
        let mut short=[0xa5;16];
        if worker_execute_scalar(&req,&mut short[..want.len()-1],&mut ||false)!=Err(Error::Limit)||short!=[0xa5;16]{return false;}
        if worker_execute_scalar(&req,&mut out,&mut ||true)!=Err(Error::Cancelled){return false;}
    }
    true
}
fn isolation_foundations_test()->bool{
    fn test()->Res<bool>{
        let mut polls=0;
        if evaluate_controlled("while(true){}",FUEL_MAX,&mut ||{polls+=1;polls>=3})!=Err(Error::Cancelled)||polls!=3{return Ok(false);}
        if evaluate_controlled("try{while(true){}}catch(e){1;}",FUEL_MAX,&mut ||true)!=Err(Error::Cancelled){return Ok(false);}
        let mut polls=0;
        if evaluate_controlled("queueMicrotask(()=>{while(true){}});",FUEL_MAX,&mut ||{polls+=1;polls>=4})!=Err(Error::Cancelled){return Ok(false);}
        if evaluate_controlled("while(true){}",100,&mut ||false)!=Err(Error::Fuel){return Ok(false);}
        let mut dom=Dom::new()?;let b=dom.seed("button","go","Go")?;dom.seed("p","status","Before")?;
        let mut realm=TrustedSession::start("let s=document.getElementById('status'); document.getElementById('go').addEventListener('click',()=>{s.textContent='Partial'; while(true){}});",5000,dom)?;
        let mut polls=0;
        if realm.click_controlled(b,5000,&mut ||{polls+=1;polls>=2})!=Err(Error::Cancelled)||realm.dom().is_some()||realm.click(b,5000)!=Err(Error::Unsupported){return Ok(false);}
        // The real worker adapter is not installed yet. Qualify the exact
        // packet contract here without accepting any external input.
        let src=b"6*7;";
        let mut packet=[0u8;WIRE_HEADER+4];
        packet[..4].copy_from_slice(b"H5JS");packet[4]=1;packet[5]=1;
        packet[8..12].copy_from_slice(&7u32.to_le_bytes());
        packet[12..16].copy_from_slice(&100u32.to_le_bytes());
        packet[16..20].copy_from_slice(&(src.len() as u32).to_le_bytes());
        packet[20..].copy_from_slice(src);
        if worker_fixture_eval(&packet,&mut ||false)!=Ok((7,Value::Number(42.0))){return Ok(false);}
        if worker_fixture_eval(&packet,&mut ||true)!=Err(Error::Cancelled){return Ok(false);}
        let mut exec=packet;exec[5]=2;
        if worker_execute_numeric(&exec,&mut ||false)!=Ok((7,42.0f64.to_bits()))||worker_execute_numeric(&packet,&mut ||false)!=Err(Error::Unsupported)||worker_execute_numeric(&exec,&mut ||true)!=Err(Error::Cancelled){return Ok(false);}
        for i in 0..packet.len(){if parse_worker_request(&packet[..i]).is_ok(){return Ok(false);}}
        let mut bad=packet;bad[4]=2;if parse_worker_request(&bad).is_ok(){return Ok(false);}
        bad=packet;bad[6]=1;if parse_worker_request(&bad).is_ok(){return Ok(false);}
        bad=packet;bad[8..12].fill(0);if parse_worker_request(&bad).is_ok(){return Ok(false);}
        bad=packet;bad[12..16].copy_from_slice(&(FUEL_MAX+1).to_le_bytes());if parse_worker_request(&bad).is_ok(){return Ok(false);}
        bad=packet;bad[16..20].copy_from_slice(&u32::MAX.to_le_bytes());if parse_worker_request(&bad).is_ok(){return Ok(false);}
        bad=packet;bad[20]=0xff;if parse_worker_request(&bad).is_ok(){return Ok(false);}
        bad=packet;bad[20..].copy_from_slice(b"[]; ");if worker_fixture_eval(&bad,&mut ||false)!=Err(Error::Unsupported){return Ok(false);}
        let mut trailing=[0u8;WIRE_HEADER+5];trailing[..packet.len()].copy_from_slice(&packet);
        Ok(parse_worker_request(&trailing).is_err()&&evaluate("6*7;",100)==Ok(Value::Number(42.0)))
    }
    test().unwrap_or(false)
}
// Called at boot with trusted fixed scripts. No untrusted HTML or network input.
pub fn self_test()->bool{
    use Value::{Number,Bool,Undefined};
    evaluate("1 + 2 * 3;",100)==Ok(Number(7.0))&&
    evaluate("let n = 0; while(n < 10){ n = n + 1; } n;",500)==Ok(Number(10.0))&&
    evaluate("const a = 4; let b = 2; if(a > b){ b = a * 2; } else { b = 0; } b;",200)==Ok(Number(8.0))&&
    evaluate("if(false){ 8; } else { 9; }",100)==Ok(Number(9.0))&&
    evaluate("/* hi */ !(2 + 3 === 6); // end",100)==Ok(Bool(true))&&
    evaluate("true === 1;",100)==Ok(Bool(false))&&
    evaluate("let x = 1;",100)==Ok(Undefined)&&
    evaluate("const x = 1; x = 2;",100)==Err(Error::ReadOnly)&&
    evaluate("let x = 1; let x = 2;",100)==Err(Error::DuplicateName)&&
    evaluate("x;",100)==Err(Error::UnknownName)&&
    evaluate("true + 1;",100)==Err(Error::Type)&&
    evaluate("1 + ;",100)==Err(Error::Syntax)&&
    evaluate("while(true){}",100)==Err(Error::Fuel)&&
    evaluate("fetch(1);",100)==Err(Error::UnknownName)&&
    evaluate("1 == 1;",100)==Err(Error::Unsupported)&&
    evaluate("let x = 3; x;",100)==Ok(Number(3.0))&&
    expanded_test()&&function_test()&&closure_exception_test()&&prototype_library_test()&&promise_test()&&dom_test()
}
// Fixed trusted tests exercise the heap, TDZ, object identity and lazy logic.
pub fn expanded_test()->bool{
    use Value::{Number,Bool,Undefined,Null,Text};
    evaluate("'Hi' + '5';",100)==Ok(Text("Hi5".encode_utf16().collect()))&&
    evaluate("'😀'.length;",100)==Ok(Number(2.0))&&
    evaluate("'abc'[1];",100)==Ok(Text("b".encode_utf16().collect()))&&
    evaluate("'\\u0041' === 'A';",100)==Ok(Bool(true))&&
    evaluate("let a=[10,20,30]; a[1] + a.length;",100)==Ok(Number(23.0))&&
    evaluate("let a=[1]; let b=a; b===a && a!==[1];",100)==Ok(Bool(true))&&
    evaluate("let a={x:3, nested:{y:[4,5]}}; a.x+a.nested.y[1];",200)==Ok(Number(8.0))&&
    evaluate("({x:1,x:2}).x;",100)==Ok(Number(2.0))&&
    evaluate("({x:1}).missing;",100)==Ok(Undefined)&&
    evaluate("null || null;",100)==Ok(Null)&&
    evaluate("false && (true + 1);",100)==Ok(Bool(false))&&
    evaluate("let x=1; {let x=2; x;} x;",100)==Ok(Number(1.0))&&
    evaluate("let x=1; {x; let x=2;}",100)==Err(Error::Uninitialized)&&
    evaluate("let x=1; {let x=x;}",100)==Err(Error::Uninitialized)&&
    evaluate("let n=0; while(n<3){let x=n; n=x+1;} n;",500)==Ok(Number(3.0))&&
    evaluate("let keep={nested:['kept']}; let i=0; while(i<600){let temp=[i,'discard']; i=i+1;} keep.nested[0];",50_000)==Ok(Text("kept".encode_utf16().collect()))&&
    evaluate("while(true){let a=[1];}",500)==Err(Error::Fuel)&&
    evaluate("({__proto__:1});",100)==Err(Error::Unsupported)
}
// Trusted function, activation stack, mutable collection and GC cycle tests.
pub fn function_test()->bool{
    use Value::{Number,Bool,Undefined,Text};
    evaluate("function add(a,b){return a+b;} add(3,4);",200)==Ok(Number(7.0))&&
    evaluate("function f(a){let x=a+1; return x;} let g=f; g(4)+g(7);",300)==Ok(Number(13.0))&&
    evaluate("let x=9; function f(x){let y=x+2; return y;} f(3)+x;",300)==Ok(Number(14.0))&&
    evaluate("let x=0; function f(){x=x+1;} f(); f(); x;",300)==Ok(Number(2.0))&&
    evaluate("function f(n){if(n<=1){return 1;} return n*f(n-1);} f(6);",1000)==Ok(Number(720.0))&&
    evaluate("function f(a){return a;} f();",100)==Ok(Undefined)&&
    evaluate("function f(){return;} f(9);",100)==Ok(Undefined)&&
    evaluate("function f(){return f();} f();",5000)==Err(Error::Limit)&&
    evaluate("function f(){let a='keep'; let i=0; while(i<600){let t=[i,'drop']; i=i+1;} return a;} f();",50_000)==Ok(Text("keep".encode_utf16().collect()))&&
    evaluate("let a=[1,2]; let b=a; b[0]=9; a[2]=3; a[0]+a.length;",300)==Ok(Number(12.0))&&
    evaluate("const a={x:1}; let b=a; b.x=7; a.y=5; a.x+a.y;",300)==Ok(Number(12.0))&&
    evaluate("let a={}; a.self=a; a.self===a;",300)==Ok(Bool(true))&&
    evaluate("let i=0; while(i<600){let a={}; a.self=a; i=i+1;} i;",50_000)==Ok(Number(600.0))&&
    evaluate("let a={}; a.__proto__={};",200)==Err(Error::Unsupported)&&
    evaluate("let a=[1]; a[100]=5;",100)==Err(Error::Limit)&&
    evaluate("return 1;",100)==Err(Error::Syntax)&&
    evaluate("function f(){function g(){return 1;} return g();} f();",500)==Ok(Number(1.0))
}
// Trusted tests for escaping closures and explicit script throws. Engine
// limits and unsupported/type errors intentionally remain non-catchable.
pub fn closure_exception_test()->bool{
    use Value::{Number,Text};
    evaluate("function make(n){return function(){n=n+1; return n;};} let a=make(0); let b=make(10); a()+a()+b();",1000)==Ok(Number(14.0))&&
    evaluate("function make(){let x=2; return [function(){x=x+1;},function(){return x;}];} let a=make(); a[0](); a[0](); a[1]();",1000)==Ok(Number(4.0))&&
    evaluate("let f=undefined; {let x='retained'; f=function(){return x;};} let i=0; while(i<600){let t=[i,'drop']; i=i+1;} f();",50_000)==Ok(Text("retained".encode_utf16().collect()))&&
    evaluate("let a=[0,0]; let i=0; while(i<2){let x=i; a[i]=function(){return x;}; i=i+1;} a[0]()+a[1]();",1000)==Ok(Number(1.0))&&
    evaluate("let n=0; try {throw 7;} catch(e){n=e+1;} n;",500)==Ok(Number(8.0))&&
    evaluate("function f(){let x=3; throw {n:x};} let n=0; try{f();}catch(e){n=e.n;} n;",500)==Ok(Number(3.0))&&
    evaluate("let n=0; try{try{throw 4;}catch(e){throw e+1;}}catch(e){n=e;} n;",500)==Ok(Number(5.0))&&
    evaluate("function f(){try{return 4;}catch(e){return 0;}} let n=f(); try{throw 6;}catch(e){n=n+e;} n;",500)==Ok(Number(10.0))&&
    evaluate("let n=1; try{n=3; throw 7;}catch(e){n=n+e;} n;",500)==Ok(Number(10.0))&&
    evaluate("let f=undefined; try{throw 'kept';}catch(e){f=function(){return e;};} f();",500)==Ok(Text("kept".encode_utf16().collect()))&&
    evaluate("throw 1;",100)==Err(Error::Thrown)&&
    evaluate("try{while(true){}}catch(e){1;}",100)==Err(Error::Fuel)
}
// Trusted fixture coverage: lexical arrows, explicit prototypes, static APIs,
// identity, shadowing, GC retention and rejected prototype cycles.
pub fn prototype_library_test()->bool{
    use Value::{Number,Bool,Null,Undefined,Text};
    evaluate("let f=x=>x+1; f(8);",500)==Ok(Number(9.0))&&
    evaluate("let f=(a,b)=>a*b; f(3,4);",500)==Ok(Number(12.0))&&
    evaluate("function make(n){return ()=>{n=n+1; return n;};} let f=make(2); f()+f();",1000)==Ok(Number(7.0))&&
    evaluate("let f=()=>({x:4}); f().x;",500)==Ok(Number(4.0))&&
    evaluate("let p={x:3}; let a=Object.create(p); a.x;",500)==Ok(Number(3.0))&&
    evaluate("let p={x:3}; let a=Object.create(p); a.x=8; a.x+p.x;",500)==Ok(Number(11.0))&&
    evaluate("let p={x:3}; let a=Object.create(p); Object.hasOwn(a,'x')===false && Object.getPrototypeOf(a)===p;",500)==Ok(Bool(true))&&
    evaluate("Object.getPrototypeOf({})===Object.prototype;",500)==Ok(Bool(true))&&
    evaluate("Object.getPrototypeOf(Object.create(null));",500)==Ok(Null)&&
    evaluate("let a={}; Object.setPrototypeOf(a,{x:7}); a.x;",500)==Ok(Number(7.0))&&
    evaluate("let a={}; let b=Object.create(a); Object.setPrototypeOf(a,b);",500)==Err(Error::Type)&&
    evaluate("Object.setPrototypeOf(Object.prototype,{});",500)==Err(Error::Type)&&
    evaluate("Object.create(null).missing;",500)==Ok(Undefined)&&
    evaluate("let a=Object.create({nested:{x:'kept'}}); let i=0; while(i<600){let t={y:i}; i=i+1;} a.nested.x;",50_000)==Ok(Text("kept".encode_utf16().collect()))&&
    evaluate("Array.isArray([]) && !Array.isArray({});",500)==Ok(Bool(true))&&
    evaluate("Math.abs(-3)+Math.max(1,5,2)+Math.min(3,4);",500)==Ok(Number(11.0))&&
    evaluate("Number.isFinite(5) && !Number.isFinite(1/0) && Number.isNaN(0/0);",500)==Ok(Bool(true))&&
    evaluate("let Math={abs:4}; Math.abs;",500)==Ok(Number(4.0))
}
// The probe reads a trusted top-level binding AFTER the microtask checkpoint.
// Script completion itself remains the pre-checkpoint completion value.
fn after_jobs(source:&str,name:&str,fuel:u32)->Res<Value>{
    let (code,slot)=Compiler::new(lex(source)?)?.compile(Some(name))?;
    Machine::run(&code,fuel.min(FUEL_MAX),slot,None,None).map(|(value,_)|value)
}
pub fn promise_test()->bool{
    use Value::{Number,Text,Promise,Bool};
    // Keep every previous fixture and report the exact failing expression
    // and observed value on the Rust host. Guest failures still return false
    // and block the boot qualification marker.
    macro_rules! check {
        ($actual:expr,$expected:expr)=>{
            {
                let actual=$actual;let expected=$expected;
                #[cfg(test)]
                assert_eq!(actual,expected,"Hi5Script fixture: {}",stringify!($actual));
                if actual!=expected{return false;}
            }
        }
    }
    check!(after_jobs("let n=0; Promise.resolve(3).then(v=>{n=v+2;}); n=1;","n",1000),Ok(Number(5.0)));
    check!(after_jobs("let n=0; Promise.resolve(3).then(v=>v+2).then(v=>{n=v*2;});","n",1000),Ok(Number(10.0)));
    check!(after_jobs("let n=0; Promise.reject(7).then(v=>1).catch(e=>{n=e;});","n",1000),Ok(Number(7.0)));
    check!(after_jobs("let n=0; Promise.resolve(1).then(v=>{throw v+4;}).catch(e=>e+2).then(v=>{n=v;});","n",1500),Ok(Number(7.0)));
    check!(after_jobs("let n=0; function f(){throw 8;} Promise.resolve(1).then(v=>f()).catch(e=>{n=e;});","n",1500),Ok(Number(8.0)));
    check!(after_jobs("let n=0; Promise.resolve(1).then(v=>Promise.resolve(v+3)).then(v=>{n=v;});","n",1500),Ok(Number(4.0)));
    check!(after_jobs("let n=0; let p=Promise.resolve(2).then(v=>v+1); Promise.resolve(1).then(v=>p).then(v=>{n=v;});","n",2000),Ok(Number(3.0)));
    check!(after_jobs("let n=''; queueMicrotask(()=>{n=n+'a'; queueMicrotask(()=>{n=n+'c';});}); Promise.resolve(1).then(v=>{n=n+'b';});","n",2000),Ok(Text("abc".encode_utf16().collect())));
    check!(after_jobs("let n=0; let p=Promise.resolve(3); p.then(v=>{n=n+v;}); p.then(v=>{n=n+v*2;});","n",2000),Ok(Number(9.0)));
    check!(after_jobs("let n=''; {let s='kept'; Promise.resolve(s).then(v=>{n=v+s;});} let i=0; while(i<600){let x={y:i}; i=i+1;}","n",50_000),Ok(Text("keptkept".encode_utf16().collect())));
    check!(after_jobs("let n=0; let p=Promise.resolve(1).then(v=>p); p.catch(e=>{n=1;});","n",2000),Ok(Number(1.0)));
    check!(evaluate("let p=Promise.resolve(2); Promise.resolve(p)===p;",500),Ok(Bool(true)));
    check!(evaluate("Promise.resolve(2);",500),Ok(Promise));
    check!(evaluate("let n=1; queueMicrotask(()=>{n=2;}); n;",500),Ok(Number(1.0)));
    check!(evaluate("Promise.resolve({then:()=>1});",500),Err(Error::Unsupported));
    check!(evaluate("function loop(){queueMicrotask(loop);} queueMicrotask(loop);",50_000),Err(Error::Limit));
    check!(evaluate("queueMicrotask(()=>{while(true){}});",100),Err(Error::Fuel));
    check!(evaluate("queueMicrotask(()=>{throw 1;});",500),Err(Error::Thrown));
    check!(after_jobs("let n=0; Promise.reject(9)['catch'](e=>{n=e;});","n",1000),Ok(Number(9.0)));
    check!(evaluate("let a={catch:4}; a.catch;",500),Ok(Number(4.0)));
    check!(evaluate("let a={}; a.catch=7; a['catch'];",500),Ok(Number(7.0)));
    check!(evaluate("let a={return:3,true:5}; a.return+a.true;",500),Ok(Number(8.0)));
    check!(evaluate("let catch=1;",100),Err(Error::Syntax));
    true
}
pub fn dom_test()->bool{dom_cases().unwrap_or(false)&&persistent_dom_cases().unwrap_or(false)&&isolation_foundations_test()&&scalar_wire_test()&&dom_wire_test().unwrap_or(false)&&persistent_wire_test().unwrap_or(false)}
fn persistent_dom_cases()->Res<bool>{
    let mut dom=Dom::new()?;
    let status=dom.seed("p","status","Before")?;
    let button=dom.seed("button","go","Go")?;
    let mut realm=TrustedSession::start("let s=document.getElementById('status'); let n=0; let p=document.createElement('p'); p.textContent='Created once'; document.body.appendChild(p); Promise.resolve('Ready').then(v=>{s.textContent=v;}); document.getElementById('go').addEventListener('click',()=>{n=n+1; if(n===1){s.textContent='First';}else{if(n===2){s.textContent='Second';}else{s.textContent='Later';}}});",5000,dom)?;
    for (count,want) in ["Ready","First","Second","Later"].iter().enumerate(){
        if count>0{realm.click(button,5000)?;}
        let d=realm.dom().ok_or(Error::Bytecode)?;
        if d.order().len()!=3||!d.text(status).is_some_and(|s|unit_eq(s,want))||!d.text(d.order()[2]).is_some_and(|s|unit_eq(s,"Created once")){return Ok(false);}
    }
    let mut dom=Dom::new()?;let b=dom.seed("button","b","Go")?;
    let mut bad=TrustedSession::start("document.getElementById('b').addEventListener('click',()=>{while(true){}});",5000,dom)?;
    if bad.click(b,100)!=Err(Error::Fuel)||bad.dom().is_some()||bad.click(b,100)!=Err(Error::Unsupported){return Ok(false);}
    let mut dom=Dom::new()?;let s=dom.seed("p","s","Before")?;let b=dom.seed("button","b","Go")?;
    let mut independent=TrustedSession::start("let s=document.getElementById('s'); document.getElementById('b').addEventListener('click',()=>{s.textContent='Other';});",5000,dom)?;
    independent.click(b,5000)?;
    Ok(independent.dom().and_then(|d|d.text(s)).is_some_and(|t|unit_eq(t,"Other"))&&realm.dom().and_then(|d|d.text(status)).is_some_and(|t|unit_eq(t,"Later")))
}
fn dom_cases()->Res<bool>{
    let mut d=Dom::new()?;let status=d.seed("p","status","Before")?;let button=d.seed("button","go","Go")?;
    let (v,d)=evaluate_dom(
        "let s=document.getElementById('status'); let b=document.querySelector('#go'); let p=document.createElement('p'); p.id='new'; p.setAttribute('class','message'); p.textContent='Added'; let detached=document.getElementById('new')===null; document.body.appendChild(p); Promise.resolve('Ready').then(v=>{s.textContent=v;}); b.addEventListener('click',()=>{s.textContent=s.textContent+' clicked';}); detached && document.getElementById('new')===p && p.getAttribute('class')==='message' && p.tagName==='P';",
        5000,d,Some(button))?;
    let ok=v==Value::Bool(true)&&d.text(status).is_some_and(|s|unit_eq(s,"Ready clicked"))&&
        d.order().len()==3&&d.text(d.order()[2]).is_some_and(|s|unit_eq(s,"Added"));
    if !ok{return Ok(false);}
    let mut d=Dom::new()?;d.seed("p","status","Before")?;
    if !matches!(evaluate_dom("document.getElementById('status').textContent='changed'; document.createElement('script');",500,d,None),Err(Error::Unsupported)){return Ok(false);}
    let mut d=Dom::new()?;d.seed("p","status","Before")?;
    if !matches!(evaluate_dom("document.getElementById('status').setAttribute('onclick','bad');",500,d,None),Err(Error::Unsupported)){return Ok(false);}
    let d=Dom::new()?;
    if !matches!(evaluate_dom("let i=0; while(i<70){let n=document.createElement('p'); i=i+1;}",5000,d,None),Err(Error::Limit)){return Ok(false);}
    let mut d=Dom::new()?;let s=d.seed("p","s","Before")?;let b=d.seed("button","b","Go")?;
    let (_,d)=evaluate_dom("let s=document.getElementById('s'); {let x='kept'; document.getElementById('b').addEventListener('click',()=>{s.textContent=x;});} let i=0; while(i<600){let x={y:i}; i=i+1;}",50_000,d,Some(b))?;
    Ok(d.text(s).is_some_and(|s|unit_eq(s,"kept"))&&evaluate("document.body;",100)==Err(Error::Unsupported))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn fixtures(){assert!(self_test());}
    #[test]fn bounds(){
        assert_eq!(evaluate(&"(".repeat(100),100),Err(Error::Limit));
        assert_eq!(evaluate(&" ".repeat(SOURCE_MAX+1),100),Err(Error::Limit));
        assert_eq!(evaluate(&";".repeat(TOKEN_MAX),100),Err(Error::Limit));
        assert_eq!(evaluate("while(true){}",u32::MAX),Err(Error::Fuel));
        assert_eq!(evaluate("1;",0),Err(Error::Fuel));
        assert_eq!(evaluate("1;",100),Ok(Value::Number(1.0)));
    }
    #[test]fn heap_scopes(){assert!(expanded_test());}
    #[test]fn calls_mutation(){assert!(function_test());}
    #[test]fn closures_exceptions(){assert!(closure_exception_test());}
    #[test]fn prototypes_library(){assert!(prototype_library_test());}
    #[test]fn promises_microtasks(){assert!(promise_test());}
    #[test]fn dom_bridge(){assert!(dom_test());}
    #[test]fn cancellation_and_worker_protocol(){assert!(isolation_foundations_test());}
    #[test]fn syntax_and_math(){
        assert_eq!(evaluate("10 - 3 - 2;",100),Ok(Value::Number(5.0)));
        assert_eq!(evaluate("-(2 + 3) * 2;",100),Ok(Value::Number(-10.0)));
        assert_eq!(evaluate("0.5 + 0.25;",100),Ok(Value::Number(0.75)));
        assert_eq!(evaluate("2 ** 3;",100),Err(Error::Unsupported));
        assert_eq!(evaluate("if(true){let x=1;}",100),Ok(Value::Undefined));
        assert_eq!(evaluate("/*",100),Err(Error::Syntax));
        assert_eq!(evaluate("1",100),Err(Error::Syntax));
        assert_eq!(evaluate("01;",100),Err(Error::Unsupported));
    }
}
