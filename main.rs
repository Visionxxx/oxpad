// Oxpad – terminal notepad for txt/md/ini etc. with md preview (^P)
mod fileio;
use crossterm::{cursor::MoveTo,event::{read,Event,KeyCode::*,KeyEventKind,KeyModifiers as M},execute,queue,
style::{Color::*,Print,ResetColor,SetBackgroundColor as Bg,SetForegroundColor as Fg},terminal::*};
use std::io::{stdout,Write};
fn b(s:&str,i:usize)->usize{s.char_indices().nth(i).map(|(b,_)|b).unwrap_or(s.len())}
fn main()->std::io::Result<()>{
let p=std::env::args().nth(1).unwrap_or("untitled.txt".into());
let(text,enc)=load(&p)?;
let mut l:Vec<String>=text.lines().map(|s|s.into()).collect();
if l.is_empty(){l.push(String::new())}
let ini=[".ini",".toml",".conf",".cfg"].iter().any(|e|p.ends_with(e));
let(mut cx,mut cy,mut off,mut pv,mut dy)=(0usize,0usize,0usize,false,false);
let mut msg=String::new();
if enc=="Latin-1"{msg="Latin-1 file, will be saved as UTF-8".into()}
let mut quit=false;
enable_raw_mode()?;execute!(stdout(),EnterAlternateScreen)?;
loop{
let(w,h)=size()?;let(w,h)=(w.max(20)as usize,(h.max(3)as usize)-1);
if cy<off{off=cy}if cy>=off+h{off=cy-h+1}
let mut o=stdout();queue!(o,Clear(ClearType::All))?;
let mut cb=false;
for i in 0..h{
queue!(o,MoveTo(0,i as u16))?;
match l.get(off+i){
None=>{queue!(o,Fg(DarkGrey),Print("~"))?}
Some(s)=>{
let s:String=s.chars().take(w).collect();let t=s.trim_start();
if pv{
if t.starts_with("```"){cb=!cb;queue!(o,Fg(DarkGrey),Print(&s))?}
else if cb{queue!(o,Fg(Green),Print(&s))?}
else if s.starts_with('#'){queue!(o,Fg(Cyan),Print(&s))?}
else if t.starts_with("- ")||t.starts_with("* "){queue!(o,Fg(Magenta),Print(" • "),ResetColor,Print(&t[2..]))?}
else if t.starts_with('>'){queue!(o,Fg(Yellow),Print(&s))?}
else{queue!(o,Print(&s))?}
}else if ini&&(t.starts_with('[')||t.starts_with(';')||t.starts_with('#')){
queue!(o,Fg(if t.starts_with('['){Cyan}else{DarkGrey}),Print(&s))?
}else{queue!(o,Print(&s))?}}}
queue!(o,ResetColor)?}
let st=format!(" OXPAD  {}{}{}  {}:{} {}  ^S=save ^P=md ^Q=quit",
if msg.is_empty(){String::new()}else{format!("{msg}  ")},p,if dy{"*"}else{""},cy+1,cx+1,if pv{"[VIEW]"}else{"[EDIT]"});
let st:String=st.chars().take(w).collect();
queue!(o,MoveTo(0,h as u16),Bg(White),Fg(Black),Print(format!("{:<1$}",st,w)),ResetColor,
MoveTo(cx as u16,(cy-off)as u16))?;o.flush()?;
if let Event::Key(k)=read()?{
if k.kind!=KeyEventKind::Press{continue}
msg.clear();
let confirmed=std::mem::take(&mut quit);
let c=k.modifiers.contains(M::CONTROL);
match k.code{
Char('q')if c=>if may_quit(dy,confirmed){break}else{quit=true;msg="UNSAVED! ^Q again to discard".into()},
Char('s')if c=>match fileio::write_atomic(p.as_ref(),(l.join("\n")+"\n").as_bytes()){
Ok(())=>{dy=false;msg="Saved!".into()}
Err(e)=>msg=format!("SAVE FAILED: {e}")},
Char('p')if c=>pv=!pv,
Up=>cy=cy.saturating_sub(1),
Down=>if cy+1<l.len(){cy+=1},
PageUp=>cy=cy.saturating_sub(h),
PageDown=>cy=(cy+h).min(l.len()-1),
Home=>cx=0,
End=>cx=l[cy].chars().count(),
Left=>if cx>0{cx-=1}else if cy>0{cy-=1;cx=l[cy].chars().count()},
Right=>if cx<l[cy].chars().count(){cx+=1}else if cy+1<l.len(){cy+=1;cx=0},
Enter=>{let i=b(&l[cy],cx);let r=l[cy].split_off(i);l.insert(cy+1,r);cy+=1;cx=0;dy=true}
Backspace=>if cx>0{let i=b(&l[cy],cx-1);l[cy].remove(i);cx-=1;dy=true}
else if cy>0{let s=l.remove(cy);cy-=1;cx=l[cy].chars().count();l[cy].push_str(&s);dy=true},
Delete=>if cx<l[cy].chars().count(){let i=b(&l[cy],cx);l[cy].remove(i);dy=true}
else if cy+1<l.len(){let s=l.remove(cy+1);l[cy].push_str(&s);dy=true},
Tab=>{let i=b(&l[cy],cx);l[cy].insert_str(i,"  ");cx+=2;dy=true}
Char(ch)if !c=>{let i=b(&l[cy],cx);l[cy].insert(i,ch);cx+=1;dy=true}
_=>{}}
cx=cx.min(l[cy].chars().count())}}
execute!(stdout(),LeaveAlternateScreen)?;disable_raw_mode()}

// A missing file is a new document. Any other read error must stop us here,
// or saving would overwrite the file with nothing.
fn load(p:&str)->std::io::Result<(String,&'static str)>{
match fileio::read_text(p.as_ref()){
Err(e)if e.kind()==std::io::ErrorKind::NotFound=>Ok((String::new(),"UTF-8")),
Err(e)=>Err(std::io::Error::new(e.kind(),format!("could not open {p}: {e}"))),
ok=>ok}}
fn may_quit(dirty:bool,confirmed:bool)->bool{!dirty||confirmed}

#[cfg(test)]
mod tests{
use super::*;
#[test]
fn latin1_is_not_opened_as_empty(){
let f=std::env::temp_dir().join(format!("oxpad_tui_latin1_{}",std::process::id()));
std::fs::write(&f,[b'b',b'l',0xE5]).unwrap();
let(t,enc)=load(f.to_str().unwrap()).unwrap();
std::fs::remove_file(&f).ok();
assert_eq!((t.as_str(),enc),("bl\u{e5}","Latin-1"));}
#[test]
fn unreadable_is_an_error_but_missing_is_new(){
assert!(load(std::env::temp_dir().to_str().unwrap()).is_err());
assert_eq!(load("/no/such/oxpad/file").unwrap().0,"");}
#[test]
fn quitting_with_changes_needs_a_second_press(){
assert!(may_quit(false,false));
assert!(!may_quit(true,false));
assert!(may_quit(true,true));}
}
