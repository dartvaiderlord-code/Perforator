//! Local-only contact book. Never export the private certificate key.
use super::*;
use std::io::{Read,Write,Cursor};
const MAX_BOOK:u64=64*1024*1024;
const MAX_CONTACTS:usize=100;
const MAX_AVATAR:usize=256*1024;
#[derive(Clone,Default,Serialize,Deserialize)]
pub struct Network{
    pub ipv6:bool,pub manual:String,pub stun:String,pub router:bool,pub predict:bool
}
#[derive(Clone,Copy,Serialize,Deserialize)]
pub struct Sample{pub settings:SpeedSettings,pub mb_per_sec:f64}
#[derive(Clone,Serialize,Deserialize)]
struct Contact{
    id:String,nick:String,own:Invite,peer:Invite,key:String,port:u16,network:Network,
    speed:SpeedSettings,avatar:Option<String>,last:Option<Sample>,best:Option<Sample>
}
#[derive(Clone,Serialize,Deserialize)]
pub struct View{
    pub id:String,pub nick:String,pub port:u16,pub speed:SpeedSettings,pub network:Network,
    pub avatar:Option<String>,pub last:Option<Sample>,pub best:Option<Sample>
}
impl Contact{
    fn view(&self)->View{View{id:self.id.clone(),nick:self.nick.clone(),port:self.port,speed:self.speed,network:self.network.clone(),avatar:self.avatar.clone(),last:self.last,best:self.best}}
}
#[derive(Default,Serialize,Deserialize)]
struct Book{entries:Vec<Contact>}
fn load(path:&Path)->Result<Book>{
    let mut f=match std::fs::File::open(path){Ok(f)=>f,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(Book::default()),Err(e)=>return Err(e.into())};
    ensure!(f.metadata()?.len()<=MAX_BOOK,"Книга контактов слишком большая");
    let mut raw=Vec::new();std::io::Read::by_ref(&mut f).take(MAX_BOOK+1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64<=MAX_BOOK,"Книга контактов слишком большая");
    let book:Book=serde_json::from_slice(&raw).context("Не удалось прочитать контакты")?;
    ensure!(book.entries.len()<=MAX_CONTACTS,"Слишком много контактов");Ok(book)
}
fn store(path:&Path,book:&Book)->Result<()>{
    let dir=path.parent().context("Нет папки контактов")?;
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]{
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir,std::fs::Permissions::from_mode(0o700))?;
    }
    let mut f=tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut f,book)?;f.flush()?;f.as_file().sync_all()?;
    f.persist(path).map_err(|e|e.error)?;Ok(())
}
fn locked<T>(path:&Path,action:impl FnOnce(&mut Book)->Result<T>)->Result<T>{
    let dir=path.parent().context("Нет папки контактов")?;std::fs::create_dir_all(dir)?;
    let lock=std::fs::OpenOptions::new().create(true).read(true).write(true).truncate(false).open(dir.join("contacts.lock"))?;
    fs2::FileExt::lock_exclusive(&lock)?;
    let mut book=load(path)?;let result=action(&mut book)?;store(path,&book)?;Ok(result)
}
pub fn list(path:&Path)->Result<Vec<View>>{Ok(load(path)?.entries.iter().map(Contact::view).collect())}
pub fn save(path:&Path,session:&mut Session,peer_json:&str,nick:&str,network:Network)->Result<View>{
    let nick=nick.trim();ensure!(!nick.is_empty()&&nick.chars().count()<=64&&!nick.chars().any(char::is_control),"Ник: 1–64 символа");
    let peer=parse_invite(peer_json)?;
    ensure!(peer.role!=session.invite.role,"Роли должны различаться");
    ensure!(peer.token!=session.invite.token,"Нельзя сохранить самого себя");
    let key=STANDARD.encode(session.secret_key.as_ref().context("Нет локального ключа")?);
    let port=session.socket.local_addr()?.port();
    let result=locked(path,|book|{
        if let Some(existing)=book.entries.iter_mut().find(|c|c.own.token==session.invite.token&&c.peer.token==peer.token){
            ensure!(existing.peer.certificate==peer.certificate,"Сертификат контакта изменился; создайте новое приглашение");
            existing.nick=nick.into();existing.peer=peer;existing.own=session.invite.clone();existing.network=network;existing.port=port;existing.speed=session.speed;
            return Ok(existing.view());
        }
        ensure!(book.entries.len()<MAX_CONTACTS,"Максимум 100 контактов");
        // Do not share one local identity among multiple contacts.
        ensure!(!book.entries.iter().any(|c|c.own.token==session.invite.token),"Для другого контакта создайте новое приглашение");
        let id=blake3::hash(format!("{}:{}",session.invite.token,peer.token).as_bytes()).to_hex().to_string();
        let entry=Contact{id,nick:nick.into(),own:session.invite.clone(),peer,key,port,network,speed:session.speed,avatar:None,last:None,best:None};
        let v=entry.view();book.entries.push(entry);Ok(v)
    })?;
    session.contact=Some((path.to_path_buf(),result.id.clone()));Ok(result)
}
pub fn restore(path:&Path,id:&str,role:Role,override_speed:Option<SpeedSettings>)->Result<(Session,String,View)>{
    let book=load(path)?;
    let c=book.entries.iter().find(|c|c.id==id).context("Контакт не найден")?;
    let mut s=Session::create_with_options(role,c.network.ipv6,c.port,&c.network.manual,&c.network.stun,c.network.router,c.network.predict)
        .context("Не удалось открыть сохранённый порт контакта")?;
    s.invite.token=c.own.token.clone();s.invite.certificate=c.own.certificate.clone();s.secret_key=Some(STANDARD.decode(&c.key)?);
    s.set_speed(override_speed.unwrap_or(c.speed))?;s.contact=Some((path.to_path_buf(),id.into()));
    let mut peer=c.peer.clone();peer.role=if role==Role::Send{Role::Receive}else{Role::Send};
    Ok((s,serde_json::to_string_pretty(&peer)?,c.view()))
}
pub fn remove(path:&Path,id:&str)->Result<()>{locked(path,|b|{let before=b.entries.len();b.entries.retain(|c|c.id!=id);ensure!(b.entries.len()!=before,"Контакт не найден");Ok(())})}
pub(crate) fn check_peer(path:&Path,id:&str,own:&Invite,peer:&Invite)->Result<()>{
    let book=load(path)?;
    let c=book.entries.iter().find(|c|c.id==id).context("Контакт удалён")?;
    ensure!(c.own.token==own.token&&c.own.certificate==own.certificate&&c.peer.token==peer.token&&c.peer.certificate==peer.certificate,
        "Приглашение не принадлежит выбранному контакту. Создайте новое приглашение для другого участника.");
    Ok(())
}
pub(crate) fn remember_success(path:&Path,id:&str,own:&Invite,peer:&Invite,remote:SocketAddr,settings:SpeedSettings,rate:Option<f64>)->Result<()>{
    locked(path,|book|{
        let c=book.entries.iter_mut().find(|c|c.id==id).context("Контакт удалён")?;
        ensure!(c.own.token==own.token&&c.own.certificate==own.certificate&&c.peer.token==peer.token&&c.peer.certificate==peer.certificate,"Идентичность контакта изменилась");
        c.own=own.clone();c.peer=peer.clone();
        if valid_addr(remote){c.peer.candidates.retain(|a|*a!=remote);c.peer.candidates.insert(0,remote);c.peer.candidates.truncate(12);}
        if let Some(rate)=rate{
            if rate.is_finite()&&rate>0.0{let sample=Sample{settings,mb_per_sec:rate};c.last=Some(sample);if c.best.is_none_or(|v|rate>v.mb_per_sec){c.best=Some(sample);}}
        }
        Ok(())
    })
}
pub fn record_success(path:&Path,id:&str,settings:SpeedSettings,rate:f64)->Result<()>{
    ensure!(rate.is_finite()&&rate>0.0,"Некорректная скорость");
    locked(path,|b|{
        let c=b.entries.iter_mut().find(|c|c.id==id).context("Контакт не найден")?;
        let sample=Sample{settings,mb_per_sec:rate};c.last=Some(sample);
        if c.best.is_none_or(|v|rate>v.mb_per_sec){c.best=Some(sample);}
        Ok(())
    })
}
pub fn set_avatar(path:&Path,id:&str,image_path:Option<&Path>)->Result<()>{
    let avatar=if let Some(p)=image_path{
        ensure!(std::fs::metadata(p)?.len()<=24*1024*1024,"Изображение больше 24 МБ");
        let mut reader=image::ImageReader::open(p)?.with_guessed_format()?;
        let mut limits=image::Limits::default();limits.max_image_width=Some(8192);limits.max_image_height=Some(8192);limits.max_alloc=Some(100*1024*1024);reader.limits(limits);
        let img=reader.decode()?.resize_to_fill(128,128,image::imageops::FilterType::Triangle);
        let mut out=Cursor::new(Vec::new());img.write_to(&mut out,image::ImageFormat::Png)?;
        ensure!(out.get_ref().len()<=MAX_AVATAR,"Аватар слишком большой");Some(STANDARD.encode(out.into_inner()))
    }else{None};
    locked(path,|b|{let c=b.entries.iter_mut().find(|c|c.id==id).context("Контакт не найден")?;c.avatar=avatar;Ok(())})
}
pub fn avatar_bytes(view:&View)->Result<Option<Vec<u8>>>{view.avatar.as_ref().map(|v|STANDARD.decode(v).map_err(anyhow::Error::from)).transpose()}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn saved_contact_reverses_roles_and_preserves_key(){
        let d=tempfile::tempdir().unwrap();let path=d.path().join("private").join("contacts.json");
        let mut a=Session::create(Role::Send,false,0,"127.0.0.1:9","").unwrap();let b=Session::create(Role::Receive,false,0,"127.0.0.1:9","").unwrap();
        let own=a.invite.token.clone();let cert=a.invite.certificate.clone();let secret=a.secret_key.clone();
        let v=save(&path,&mut a,&b.configuration().unwrap(),"Друг",Network::default()).unwrap();drop(a);
        let (a,peer,_)=restore(&path,&v.id,Role::Receive,None).unwrap();
        assert_eq!(a.invite.token,own);assert_eq!(a.invite.certificate,cert);assert_eq!(a.secret_key,secret);
        assert_eq!(parse_invite(&peer).unwrap().role,Role::Send);
        record_success(&path,&v.id,SpeedSettings::default(),7.5).unwrap();record_success(&path,&v.id,SpeedSettings::default(),6.0).unwrap();
        let view=list(&path).unwrap().remove(0);assert_eq!(view.best.unwrap().mb_per_sec,7.5);assert_eq!(view.last.unwrap().mb_per_sec,6.0);
        let json=serde_json::to_string(&view).unwrap();assert!(!json.contains(&own));assert!(!json.contains("certificate"));
        remove(&path,&v.id).unwrap();assert!(list(&path).unwrap().is_empty());
    }
}

#[cfg(test)]
mod connection_tests{
    use super::*;
    #[test]fn contacts_connect_in_reverse_direction(){
        let dir=tempfile::tempdir().unwrap();let abook=dir.path().join("a").join("contacts.json");let bbook=dir.path().join("b").join("contacts.json");
        let mut a=Session::create(Role::Send,false,0,"127.0.0.1:9","").unwrap();
        let mut b=Session::create(Role::Receive,false,0,"127.0.0.1:9","").unwrap();
        let aa=SocketAddr::new(Ipv4Addr::LOCALHOST.into(),a.socket.local_addr().unwrap().port());
        let bb=SocketAddr::new(Ipv4Addr::LOCALHOST.into(),b.socket.local_addr().unwrap().port());
        a.invite.candidates=vec![aa];b.invite.candidates=vec![bb];
        let aj=a.configuration().unwrap();let bj=b.configuration().unwrap();
        let av=save(&abook,&mut a,&bj,"B",Network{manual:aa.to_string(),..Default::default()}).unwrap();
        let bv=save(&bbook,&mut b,&aj,"A",Network{manual:bb.to_string(),..Default::default()}).unwrap();
        drop(a);drop(b);
        let (a,ap,_)=restore(&abook,&av.id,Role::Receive,None).unwrap();
        let (b,bp,_)=restore(&bbook,&bv.id,Role::Send,None).unwrap();
        let data=vec![31u8;1024*1024+37];let src=dir.path().join("source");std::fs::write(&src,&data).unwrap();let dst=dir.path().join("dst");std::fs::create_dir(&dst).unwrap();
        let receiver=std::thread::spawn(move||a.run(&ap,&dst,Arc::new(AtomicBool::new(false)),&|_|{}));
        b.run(&bp,&src,Arc::new(AtomicBool::new(false)),&|_|{}).unwrap();
        assert_eq!(std::fs::read(receiver.join().unwrap().unwrap()).unwrap(),data);
    }
}
