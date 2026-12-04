//! Hi5Script 0.1: original Rust lexer, compiler and bytecode interpreter.
//! Trusted fixtures only until a user-mode worker and broker are qualified.
//! Deliberately limited ECMAScript subset; unsupported grammar fails closed.
//! No JIT, external engine, ambient capabilities, or automatic semicolon insertion.
use alloc::vec::Vec;

const SOURCE_MAX:usize=8192;
const TOKEN_MAX:usize=4096;
const CODE_MAX:usize=4096;
const VAR_MAX:usize=64;
const STACK_MAX:usize=128;
const DEPTH_MAX:usize=32;
const FUEL_MAX:u32=50_000;

#[derive(Debug,Clone,Copy,PartialEq)]
pub enum Value{Undefined,Number(f64),Bool(bool)}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Error{Syntax,Unsupported,UnknownName,DuplicateName,ReadOnly,Type,Limit,Fuel,Bytecode}
type Res<T>=Result<T,Error>;
#[derive(Debug,Clone,Copy,PartialEq)]
enum Token<'a>{
    Num(f64),Name(&'a str),Let,Const,True,False,If,Else,While,
    LParen,RParen,LBrace,RBrace,Semi,Assign,Plus,Minus,Star,Slash,Mod,
    Not,Eq,Ne,Lt,Le,Gt,Ge,Eof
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
                "var"|"return"|"function"|"class"|"new"|"null"|"undefined"|"for"|"do"|
                "switch"|"break"|"continue"|"throw"|"try"|"catch"|"finally"|"this"|"delete"|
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
        }else if b[i..].starts_with(b"==="){i+=3;Token::Eq}
        else if b[i..].starts_with(b"!=="){i+=3;Token::Ne}
        else if b[i..].starts_with(b"<="){i+=2;Token::Le}
        else if b[i..].starts_with(b">="){i+=2;Token::Ge}
        else{
            // Reject unsupported multi-character operators rather than reinterpret them.
            if [b"==".as_slice(),b"!=",b"++",b"--",b"**",b"+=",b"-=",b"*=",b"/=",b"%=",b"=>",b"<<",b">>"]
                .iter().any(|p|b[i..].starts_with(p)){return Err(Error::Unsupported);}
            i+=1;match b[start]{
                b'('=>Token::LParen,b')'=>Token::RParen,b'{'=>Token::LBrace,b'}'=>Token::RBrace,
                b';'=>Token::Semi,b'='=>Token::Assign,b'+'=>Token::Plus,b'-'=>Token::Minus,
                b'*'=>Token::Star,b'/'=>Token::Slash,b'%'=>Token::Mod,b'!'=>Token::Not,
                b'<'=>Token::Lt,b'>'=>Token::Gt,_=>return Err(Error::Unsupported)
            }
        };
        out.push(t);
    }
    out.push(Token::Eof);Ok(out)
}
#[derive(Debug,Clone,Copy)]
enum Op{
    Push(Value),Load(usize),Store(usize),Complete,Clear,
    Neg,Not,Add,Sub,Mul,Div,Mod,Eq,Ne,Lt,Le,Gt,Ge,
    Jump(usize),JumpFalse(usize),Halt
}
struct Compiler<'a>{
    tokens:Vec<Token<'a>>,pos:usize,code:Vec<Op>,names:Vec<(&'a str,bool)>
}
impl<'a> Compiler<'a>{
    fn new(tokens:Vec<Token<'a>>)->Res<Self>{
        let mut code=Vec::new();let mut names=Vec::new();
        code.try_reserve_exact(CODE_MAX).map_err(|_|Error::Limit)?;
        names.try_reserve_exact(VAR_MAX).map_err(|_|Error::Limit)?;
        Ok(Self{tokens,pos:0,code,names})
    }
    fn peek(&self)->Token<'a>{self.tokens.get(self.pos).copied().unwrap_or(Token::Eof)}
    fn take(&mut self)->Token<'a>{let t=self.peek();if t!=Token::Eof{self.pos+=1;}t}
    fn eat(&mut self,t:Token<'a>)->bool{if self.peek()==t{self.take();true}else{false}}
    fn expect(&mut self,t:Token<'a>)->Res<()>{if self.eat(t){Ok(())}else{Err(Error::Syntax)}}
    fn emit(&mut self,op:Op)->Res<usize>{
        if self.code.len()>=CODE_MAX{return Err(Error::Limit);}
        let i=self.code.len();self.code.push(op);Ok(i)
    }
    fn slot(&self,n:&str)->Res<usize>{self.names.iter().position(|(s,_)|*s==n).ok_or(Error::UnknownName)}
    fn depth(d:usize)->Res<()>{if d>DEPTH_MAX{Err(Error::Limit)}else{Ok(())}}
    fn compile(mut self)->Res<Vec<Op>>{
        while self.peek()!=Token::Eof{self.statement(0)?;}
        self.emit(Op::Halt)?;Ok(self.code)
    }
    fn block(&mut self,d:usize)->Res<()>{
        Self::depth(d)?;self.expect(Token::LBrace)?;
        while self.peek()!=Token::RBrace{
            if self.peek()==Token::Eof{return Err(Error::Syntax);}
            self.statement(d)?;
        }
        self.expect(Token::RBrace)
    }
    fn statement(&mut self,d:usize)->Res<()>{
        Self::depth(d)?;
        match self.peek(){
            Token::Let|Token::Const=>{
                // Lexical scope/TDZ/hoisting are not implemented. Declarations
                // only at top level, with initializer and unique names.
                if d!=0{return Err(Error::Unsupported);}
                let constant=self.take()==Token::Const;
                let Token::Name(n)=self.take()else{return Err(Error::Syntax);};
                if self.names.iter().any(|(s,_)|*s==n){return Err(Error::DuplicateName);}
                if self.names.len()>=VAR_MAX{return Err(Error::Limit);}
                self.expect(Token::Assign)?;self.expr(0,0)?;self.expect(Token::Semi)?;
                let i=self.names.len();self.names.push((n,constant));
                self.emit(Op::Store(i))?;self.emit(Op::Clear)?;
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
                self.take();self.take();let i=self.slot(n)?;
                if self.names[i].1{return Err(Error::ReadOnly);}
                self.expr(0,0)?;self.expect(Token::Semi)?;
                self.emit(Op::Store(i))?;self.emit(Op::Load(i))?;self.emit(Op::Complete)?;
            }
            _=>{
                self.expr(0,0)?;self.expect(Token::Semi)?;self.emit(Op::Complete)?;
            }
        }
        Ok(())
    }
    fn expr(&mut self,min:u8,d:usize)->Res<()>{
        Self::depth(d)?;
        match self.take(){
            Token::Num(x)=>{self.emit(Op::Push(Value::Number(x)))?;}
            Token::True=>{self.emit(Op::Push(Value::Bool(true)))?;}
            Token::False=>{self.emit(Op::Push(Value::Bool(false)))?;}
            Token::Name(n)=>{let slot=self.slot(n)?;self.emit(Op::Load(slot))?;}
            Token::LParen=>{self.expr(0,d+1)?;self.expect(Token::RParen)?;}
            Token::Minus=>{self.expr(5,d+1)?;self.emit(Op::Neg)?;}
            Token::Not=>{self.expr(5,d+1)?;self.emit(Op::Not)?;}
            _=>return Err(Error::Syntax)
        }
        loop{
            let (prec,op)=match self.peek(){
                Token::Eq=>(1,Op::Eq),Token::Ne=>(1,Op::Ne),
                Token::Lt=>(2,Op::Lt),Token::Le=>(2,Op::Le),
                Token::Gt=>(2,Op::Gt),Token::Ge=>(2,Op::Ge),
                Token::Plus=>(3,Op::Add),Token::Minus=>(3,Op::Sub),
                Token::Star=>(4,Op::Mul),Token::Slash=>(4,Op::Div),Token::Mod=>(4,Op::Mod),
                _=>break
            };
            if prec<min{break;}
            self.take();self.expr(prec+1,d+1)?;self.emit(op)?;
        }
        Ok(())
    }
}
struct Machine{
    vars:[Value;VAR_MAX],stack:[Value;STACK_MAX],sp:usize,completion:Value
}
impl Machine{
    fn push(&mut self,v:Value)->Res<()>{
        if self.sp==STACK_MAX{return Err(Error::Limit);}
        self.stack[self.sp]=v;self.sp+=1;Ok(())
    }
    fn pop(&mut self)->Res<Value>{
        if self.sp==0{return Err(Error::Bytecode);}
        self.sp-=1;Ok(self.stack[self.sp])
    }
    fn run(code:&[Op],mut fuel:u32)->Res<Value>{
        let mut m=Self{vars:[Value::Undefined;VAR_MAX],stack:[Value::Undefined;STACK_MAX],sp:0,completion:Value::Undefined};
        let mut pc=0;
        loop{
            if fuel==0{return Err(Error::Fuel);}fuel-=1;
            let op=*code.get(pc).ok_or(Error::Bytecode)?;pc+=1;
            match op{
                Op::Push(v)=>m.push(v)?,
                Op::Load(i)=>{let v=*m.vars.get(i).ok_or(Error::Bytecode)?;m.push(v)?;}
                Op::Store(i)=>{let v=m.pop()?;*m.vars.get_mut(i).ok_or(Error::Bytecode)?=v;}
                Op::Complete=>m.completion=m.pop()?,
                Op::Clear=>m.completion=Value::Undefined,
                Op::Jump(t)=>{if t>=code.len(){return Err(Error::Bytecode);}pc=t;}
                Op::JumpFalse(t)=>{
                    let Value::Bool(v)=m.pop()?else{return Err(Error::Type);};
                    if !v{if t>=code.len(){return Err(Error::Bytecode);}pc=t;}
                }
                Op::Halt=>{if m.sp!=0{return Err(Error::Bytecode);}return Ok(m.completion);}
                Op::Neg=>{let Value::Number(x)=m.pop()?else{return Err(Error::Type);};m.push(Value::Number(-x))?;}
                Op::Not=>{let Value::Bool(x)=m.pop()?else{return Err(Error::Type);};m.push(Value::Bool(!x))?;}
                Op::Eq|Op::Ne=>{
                    let b=m.pop()?;let a=m.pop()?;let equal=a==b;
                    m.push(Value::Bool(if matches!(op,Op::Eq){equal}else{!equal}))?;
                }
                Op::Add|Op::Sub|Op::Mul|Op::Div|Op::Mod|Op::Lt|Op::Le|Op::Gt|Op::Ge=>{
                    let Value::Number(b)=m.pop()?else{return Err(Error::Type);};
                    let Value::Number(a)=m.pop()?else{return Err(Error::Type);};
                    // Rust f64 remainder can lower to a platform fmod symbol;
                    // keep remainder out of this first freestanding version.
                    let v=match op{
                        Op::Add=>Value::Number(a+b),Op::Sub=>Value::Number(a-b),
                        Op::Mul=>Value::Number(a*b),Op::Div=>Value::Number(a/b),
                        Op::Mod=>return Err(Error::Unsupported),
                        Op::Lt=>Value::Bool(a<b),Op::Le=>Value::Bool(a<=b),
                        Op::Gt=>Value::Bool(a>b),Op::Ge=>Value::Bool(a>=b),
                        _=>return Err(Error::Bytecode)
                    };m.push(v)?;
                }
            }
        }
    }
}
pub fn evaluate(source:&str,fuel:u32)->Res<Value>{
    let code=Compiler::new(lex(source)?)?.compile()?;
    Machine::run(&code,fuel.min(FUEL_MAX))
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
    evaluate("let x = 3; x;",100)==Ok(Number(3.0))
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
    #[test]fn syntax_and_math(){
        assert_eq!(evaluate("10 - 3 - 2;",100),Ok(Value::Number(5.0)));
        assert_eq!(evaluate("-(2 + 3) * 2;",100),Ok(Value::Number(-10.0)));
        assert_eq!(evaluate("0.5 + 0.25;",100),Ok(Value::Number(0.75)));
        assert_eq!(evaluate("2 ** 3;",100),Err(Error::Unsupported));
        assert_eq!(evaluate("if(true){let x=1;}",100),Err(Error::Unsupported));
        assert_eq!(evaluate("/*",100),Err(Error::Syntax));
        assert_eq!(evaluate("1",100),Err(Error::Syntax));
        assert_eq!(evaluate("01;",100),Err(Error::Unsupported));
    }
}
