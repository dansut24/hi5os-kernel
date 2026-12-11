//! Bounded UTF-16 path helpers for the legacy Win32 MAX_PATH contract.
//! Pure lexical operations: never grant file access or resolve host paths.
pub const MAX:usize=260;
fn sep(c:u16)->bool{c==92||c==47}
fn drive(p:&[u16])->bool{p.len()>=2&&((65..=90).contains(&p[0])||(97..=122).contains(&p[0]))&&p[1]==58}
pub fn root(p:&[u16])->usize{
    if drive(p){return if p.get(2).is_some_and(|&c|sep(c)){3}else{2};}
    if p.len()>=2&&sep(p[0])&&sep(p[1]){
        let Some(server)=p[2..].iter().position(|&c|sep(c)).map(|n|n+2)else{return p.len();};
        if server==2{return p.len();}
        return p[server+1..].iter().position(|&c|sep(c)).map(|n|n+server+1).unwrap_or(p.len());
    }
    if p.first().is_some_and(|&c|sep(c)){1}else{0}
}
pub fn filename(p:&[u16])->usize{
    p.iter().rposition(|&c|sep(c)||c==58).map_or(0,|i|i+1)
}
pub fn extension(p:&[u16])->usize{
    let start=filename(p);let mut dot=p.len();
    for i in start..p.len(){match p[i]{46=>dot=i,32=>dot=p.len(),_=>{}}}dot
}
pub fn remove_file(p:&[u16])->usize{
    let r=root(p);if p.len()<=r{return p.len();}
    if let Some(i)=p.iter().rposition(|&c|sep(c)){i.max(r)}else{r}
}
pub fn relative(p:&[u16])->bool{!drive(p)&&!p.first().is_some_and(|&c|sep(c))}
pub fn drive_number(p:&[u16])->Option<u32>{if drive(p){Some((p[0]|32)as u32-97)}else{None}}
pub fn network(p:&[u16])->bool{p.len()>=2&&p[0]==92&&p[1]==92&&p.get(2).is_some_and(|&c|c!=63&&c!=46)}
pub fn canonical(p:&[u16])->Option<alloc::vec::Vec<u16>>{
    if p.len()>=MAX||p.contains(&0){return None;}
    // Device/extended and drive-relative paths need their own namespace policy.
    if p.len()>=2&&sep(p[0])&&sep(p[1])&&!network(p)||drive(p)&&root(p)==2{return None;}
    let r=root(p);
    let mut out=alloc::vec::Vec::from(&p[..r]);
    for c in &mut out{if sep(*c){*c=92;}}
    let mut offsets=alloc::vec::Vec::new();
    for part in p[r..].split(|&c|sep(c)){
        if part.is_empty()||part==[46]{continue;}
        if part==[46,46]{
            if let Some(at)=offsets.pop(){out.truncate(at);}
            else if r==0{return None;}
            continue;
        }
        let at=out.len();if !out.is_empty()&&out.last()!=Some(&92){out.push(92);}
        offsets.push(at);out.extend_from_slice(part);
        if out.len()>=MAX{return None;}
    }
    if out.is_empty(){out.push(92);}
    Some(out)
}
pub fn combine(dir:&[u16],file:&[u16])->Option<alloc::vec::Vec<u16>>{
    if !relative(file){
        if drive(file)||network(file){return canonical(file);}
        if drive(dir)&&file.first().is_some_and(|&c|sep(c)){
            let mut p=alloc::vec::Vec::from(&dir[..2]);p.extend_from_slice(file);return canonical(&p);
        }
        return canonical(file);
    }
    let mut p=alloc::vec::Vec::from(dir);
    if !p.is_empty()&&!file.is_empty()&&!p.last().is_some_and(|&c|sep(c)){p.push(92);}
    p.extend_from_slice(file);canonical(&p)
}
pub fn self_test()->bool{
    let w=|s:&str|s.encode_utf16().collect::<alloc::vec::Vec<_>>();
    let p=w("C:\\Users\\Dan\\notepad++.exe");
    remove_file(&p)==12&&filename(&p)==13&&extension(&p)==22
        &&remove_file(&w("C:\\file"))==3&&remove_file(&w("C:\\"))==3
        &&remove_file(&w("file"))==0&&remove_file(&w("\\\\server\\share\\file"))==14
        &&drive_number(&w("z:\\x"))==Some(25)&&relative(&w("notes.txt"))&&!relative(&w("C:\\x"))
        &&combine(&w("C:\\Users"),&w("..\\Docs\\α.txt"))==Some(w("C:\\Docs\\α.txt"))
        &&canonical(&w("C:\\a\\.\\b\\..\\c"))==Some(w("C:\\a\\c"))
        &&canonical(&w("\\\\?\\C:\\x")).is_none()
}
