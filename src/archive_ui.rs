// Hi5Archive graphical shell: no command entry or third-party executable.
impl Ui{
    fn archive_allowed(fs:&crate::hi5fs::Fs,id:u32)->bool{
        let mut p=id;for _ in 0..64{if p==crate::hi5fs::HOME{return true;}let Some(e)=fs.entry(p)else{return false;};if e.parent==p||e.parent==0{return false;}p=e.parent;}false
    }
    fn archive_ids(&self)->alloc::vec::Vec<u32>{
        let Some(fs)=self.hi5fs.as_ref()else{return alloc::vec::Vec::new();};
        let dir=self.native[11].archive_dir;if !Self::archive_allowed(fs,dir){return alloc::vec::Vec::new();}
        let mut entries:alloc::vec::Vec<_>=fs.entries().iter().filter(|e|e.parent==dir&&(e.dir||e.owner==1)).collect();
        entries.sort_unstable_by(|a,b|b.dir.cmp(&a.dir).then(a.name().cmp(b.name())));entries.iter().map(|e|e.id).collect()
    }
    fn archive_open(&mut self,id:Option<u32>,folder:u32,inspect:bool){
        if self.auth.stage!=0{return;}if self.hi5fs.is_none(){self.fs_mount(false);}
        let folder=self.hi5fs.as_ref().and_then(|f|id.and_then(|v|f.entry(v)).filter(|e|Self::archive_allowed(f,e.id)).map(|e|e.parent)).unwrap_or(folder);
        let folder=self.hi5fs.as_ref().filter(|f|Self::archive_allowed(f,folder)&&f.entry(folder).is_some_and(|e|e.dir)).map_or(crate::hi5fs::DOCUMENTS,|_|folder);
        let n=&mut self.native[11];n.archive_dir=folder;n.archive_selected=id;n.archive_page=0;n.archive_preview.clear();n.archive_member_page=0;n.msg=alloc::string::String::from("Select a file or folder to compress, or open an archive");
        let ids=self.archive_ids();if let Some(i)=ids.iter().position(|v|Some(*v)==id){self.native[11].archive_page=i/self.archive_rows();}
        self.select(App::Native(11));if inspect&&id.is_some(){self.archive_action(1);}else{self.draw();}
    }
    fn archive_toolbar(&self,i:usize)->Rect{let r=self.win;let w=r.w.saturating_sub(44)/6;Rect{x:r.x+22+i*w,y:r.y+92,w:w.saturating_sub(5),h:32}}
    fn archive_area(&self)->Rect{let r=self.win;Rect{x:r.x+22,y:r.y+155,w:r.w.saturating_sub(44),h:r.h.saturating_sub(272)}}
    fn archive_rows(&self)->usize{self.archive_area().h.saturating_sub(36).checked_div(27).unwrap_or(0).max(1)}
    fn archive_page_button(&self,i:usize)->Rect{let r=self.win;let w=74;Rect{x:r.x+22+i*(w+5),y:r.y+r.h-75,w,h:29}}
    fn archive_draw(&self,q:Palette){
        let c=&self.c;let r=self.win;let x=r.x+22;let right=r.x+r.w-22;let y=r.y+58;let s=&self.native[11];
        c.text_limit(x,y,"Archive manager  |  ZIP / TAR",q.ink,true,right);
        for (i,label) in ["Up","Open","Extract","ZIP","TAR","Explorer"].iter().enumerate(){self.button(self.archive_toolbar(i),label,if i==2{BLUE}else{q.sub},if i==2{WHITE}else{q.ink});}
        let Some(fs)=self.hi5fs.as_ref()else{c.text_limit(x,y+82,"No mounted Hi5FS volume. Select Explorer to mount it.",q.muted,false,right);return;};
        let path=fs.path(s.archive_dir);c.text_limit(x,y+70,&path,q.muted,false,right);
        let a=self.archive_area();let half=a.w/2;let split=a.x+half;c.round(a.x,a.y,half.saturating_sub(5),a.h,7,q.sub);c.round(split+4,a.y,a.w-half-4,a.h,7,q.sub);
        c.text_limit(a.x+7,a.y+3,"Files and folders",q.ink,true,split-6);c.text_limit(split+11,a.y+3,"Archive contents",q.ink,true,right-5);
        let rows=self.archive_rows();let ids=self.archive_ids();
        for (i,id) in ids.iter().skip(s.archive_page*rows).take(rows).enumerate(){let Some(e)=fs.entry(*id)else{continue;};let yy=a.y+32+i*27;if yy+25>a.y+a.h{break;}
            if s.archive_selected==Some(*id){c.round(a.x+3,yy,half.saturating_sub(11),25,4,q.edge);}
            c.text_limit(a.x+7,yy+1,if e.dir{"DIR"}else{"FILE"},q.muted,false,a.x+52);c.text_limit(a.x+55,yy+1,e.name(),q.ink,false,split-9);
        }
        if s.archive_preview.is_empty(){c.text_limit(split+11,a.y+34,"Open ZIP or TAR",q.muted,false,right-5);}
        else{for (i,(name,dir,size)) in s.archive_preview.iter().skip(s.archive_member_page*rows).take(rows).enumerate(){let yy=a.y+32+i*27;if yy+25>a.y+a.h{break;}let t=if *dir{alloc::format!("{}/",name)}else{alloc::format!("{}  [{} B]",name,size)};c.text_limit(split+11,yy+1,&t,q.ink,false,right-5);}}
        for (i,t) in ["Files <","Files >","Items <","Items >"].iter().enumerate(){self.button(self.archive_page_button(i),t,q.sub,q.ink);}
        let dest=fs.entry(s.archive_selected.unwrap_or(0)).map_or("Choose a file or folder",|e|e.name());c.text_limit(x,r.y+r.h-110,&alloc::format!("Selected: {} | output beside source",dest),q.muted,false,right);
        c.text_limit(x,r.y+r.h-36,&s.msg,q.ink,false,right);
    }
    fn archive_load(&mut self,id:u32)->Result<alloc::vec::Vec<crate::hi5archive::Member>,&'static str>{
        let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;let e=fs.entry(id).ok_or("Select an archive")?;
        if e.dir||e.owner!=1||!Self::archive_allowed(fs,id){return Err("Select a user archive");}
        if e.len as usize>crate::hi5archive::LIMIT{return Err("Archive exceeds 4 MiB limit");}
        let mut d=self.store.hi5disk().ok_or("Data disk unavailable")?;let b=fs.read(&mut d,id)?;crate::hi5archive::decode(e.name(),&b)
    }
    fn archive_collect(fs:&crate::hi5fs::Fs,d:&mut impl crate::hi5fs::Device,id:u32,path:alloc::string::String,depth:usize,total:&mut usize,out:&mut alloc::vec::Vec<crate::hi5archive::Member>)->Result<(),&'static str>{
        if depth>8||out.len()>=crate::hi5archive::COUNT||path.len()>192{return Err("Archive path/member limit");}
        let e=fs.entry(id).ok_or("Source missing")?;if e.owner!=1{return Err("Protected entry");}
        if !e.dir{*total=total.checked_add(e.len as usize).ok_or("Archive limit")?;if *total>crate::hi5archive::LIMIT{return Err("Archive source exceeds 4 MiB");}}
        let data=if e.dir{alloc::vec::Vec::new()}else{fs.read(d,id)?};out.push(crate::hi5archive::Member{name:path.clone(),dir:e.dir,data});
        if e.dir{for child in fs.entries().iter().filter(|e|e.parent==id){Self::archive_collect(fs,d,child.id,alloc::format!("{}/{}",path,child.name()),depth+1,total,out)?;}}Ok(())
    }
    fn archive_output(fs:&crate::hi5fs::Fs,parent:u32,stem:&str,suffix:&str)->Result<alloc::string::String,&'static str>{
        for i in 1..=99{let tail=if i==1{alloc::string::String::from(suffix)}else{alloc::format!("-{}{}",i,suffix)};let mut base=stem;while base.len()+tail.len()>64{base=&base[..base.char_indices().last().ok_or("Name too long")?.0];}
            let n=alloc::format!("{}{}",base,tail);if fs.child(parent,&n).is_none(){return Ok(n);}}
        Err("No unused output name")
    }
    fn archive_action(&mut self,j:usize){
        if self.auth.stage!=0{return;}if self.hi5fs.is_none(){self.fs_mount(false);}
        let id=self.native[11].archive_selected;let dir=self.native[11].archive_dir;
        if j==5{self.select(App::Files);self.fs_enter();if self.hi5fs.as_ref().is_some_and(|f|Self::archive_allowed(f,dir)){self.fs_cwd=dir;self.fs_selected=id;self.fs_preview.clear();self.draw();}return;}
        let result=(||->Result<alloc::string::String,&'static str>{
            if j==0{let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;if dir!=crate::hi5fs::HOME{let p=fs.entry(dir).ok_or("Folder missing")?.parent;if Self::archive_allowed(fs,p){self.native[11].archive_dir=p;}}
                self.native[11].archive_selected=None;self.native[11].archive_page=0;self.native[11].archive_preview.clear();return Ok(alloc::string::String::from("Choose a file or folder"));}
            let id=id.ok_or("Select a file or folder")?;let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;let e=*fs.entry(id).ok_or("Selection missing")?;if e.parent!=dir||!Self::archive_allowed(fs,id){return Err("Selection outside current folder");}
            if j==1&&e.dir{self.native[11].archive_dir=id;self.native[11].archive_selected=None;self.native[11].archive_page=0;self.native[11].archive_preview.clear();return Ok(alloc::string::String::from("Folder opened"));}
            if j==1||j==2{let members=self.archive_load(id)?;let total:usize=members.iter().map(|m|m.data.len()).sum();
                self.native[11].archive_preview=members.iter().map(|m|(m.name.clone(),m.dir,m.data.len())).collect();self.native[11].archive_member_page=0;
                if j==1{serial::line("H5K: HI5ARCHIVE_OPEN_OK");return Ok(alloc::format!("Verified {} entries | {} bytes",members.len(),total));}
                let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let stem=e.name().rsplit_once('.').map_or(e.name(),|(s,_)|s);let name=Self::archive_output(fs,dir,stem,"-extracted")?;let views:alloc::vec::Vec<_>=members.iter().map(|m|(m.name.as_str(),m.dir,m.data.as_slice())).collect();let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
                fs.create_tree(&mut disk,dir,&name,&views,crate::security::now().unwrap_or(0))?;serial::line("H5K: HI5ARCHIVE_EXTRACT_OK");return Ok(alloc::format!("Extracted {} entries to {}",members.len(),name));
            }
            if j==3||j==4{let mut d=self.store.hi5disk().ok_or("Data disk unavailable")?;let mut members=alloc::vec::Vec::new();let mut total=0usize;Self::archive_collect(fs,&mut d,id,alloc::string::String::from(e.name()),1,&mut total,&mut members)?;
                let bytes=if j==3{crate::hi5archive::make_zip(&members)?}else{crate::hi5archive::make_tar(&members)?};let ext=if j==3{".zip"}else{".tar"};let name=Self::archive_output(fs,dir,e.name(),ext)?;let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let new=fs.create(&mut d,dir,&name,&bytes,crate::security::now().unwrap_or(0))?;
                self.native[11].archive_selected=Some(new);self.native[11].archive_preview=members.iter().map(|m|(m.name.clone(),m.dir,m.data.len())).collect();self.native[11].archive_member_page=0;
                serial::line(if j==3{"H5K: HI5ARCHIVE_ZIP_CREATED"}else{"H5K: HI5ARCHIVE_TAR_CREATED"});return Ok(alloc::format!("Created {} ({} bytes)",name,bytes.len()));
            }Err("Unknown archive action")
        })();
        self.native[11].msg=match result{Ok(v)=>v,Err(e)=>{serial::write("H5K: HI5ARCHIVE_REJECTED|");serial::line(e);alloc::string::String::from(e)}};
        let ids=self.archive_ids();let rows=self.archive_rows();if let Some(i)=ids.iter().position(|v|Some(*v)==self.native[11].archive_selected){self.native[11].archive_page=i/rows;}self.draw();
    }
    fn archive_click(&mut self,x:usize,y:usize){
        for j in 0..6{if self.archive_toolbar(j).hit(x,y){self.archive_action(j);return;}}
        let rows=self.archive_rows();let ids=self.archive_ids();for j in 0..4{if self.archive_page_button(j).hit(x,y){let n=&mut self.native[11];match j{0=>n.archive_page=n.archive_page.saturating_sub(1),1=>n.archive_page=(n.archive_page+1).min(ids.len().saturating_sub(1)/rows),2=>n.archive_member_page=n.archive_member_page.saturating_sub(1),_=>n.archive_member_page=(n.archive_member_page+1).min(n.archive_preview.len().saturating_sub(1)/rows)}self.draw();return;}}
        let a=self.archive_area();if x>=a.x&&x<a.x+a.w/2&&y>=a.y+32&&y<a.y+a.h{let i=self.native[11].archive_page*rows+(y-a.y-32)/27;if let Some(&id)=ids.get(i){if self.native[11].archive_selected==Some(id){self.archive_action(1);return;}self.native[11].archive_selected=Some(id);self.native[11].archive_preview.clear();self.native[11].archive_member_page=0;self.native[11].msg=alloc::string::String::from("Open, extract, or create an archive");self.draw();}}
    }
    fn archive_key(&mut self,key:u8){if self.ctrl{match key{0x31=>self.archive_action(3),0x14=>self.archive_action(4),0x12=>self.archive_action(2),0x18=>self.archive_action(5),_=>{}}return;}match key{0x1c=>self.archive_action(1),0x0e=>self.archive_action(0),_=>{}}}
}
