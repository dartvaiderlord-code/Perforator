use super::*;
use socket2::{Domain,Protocol,Socket,Type};
use std::thread::{self,JoinHandle};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum IpMode { V4, V6, Dual }
impl IpMode {
    pub fn supports(self,a:SocketAddr)->bool{match self{Self::V4=>a.is_ipv4(),Self::V6=>a.is_ipv6(),Self::Dual=>true}}
    pub fn socket_addr(self,a:SocketAddr)->SocketAddr{
        match (self,a){(Self::Dual,SocketAddr::V4(v))=>SocketAddr::new(v.ip().to_ipv6_mapped().into(),v.port()),_=>a}
    }
}
pub(crate) fn normalize_addr(a:SocketAddr)->SocketAddr{
    match a{SocketAddr::V6(v)=>v.ip().to_ipv4_mapped().map(|ip|SocketAddr::new(ip.into(),v.port())).unwrap_or(a),_=>a}
}
pub(crate) fn bind_socket(v6_only:bool,port:u16)->Result<(UdpSocket,IpMode)>{
    let ipv6=||->Result<UdpSocket>{let s=Socket::new(Domain::IPV6,Type::DGRAM,Some(Protocol::UDP))?;s.set_only_v6(v6_only)?;s.bind(&SocketAddr::new(Ipv6Addr::UNSPECIFIED.into(),port).into())?;Ok(s.into())};
    match ipv6(){Ok(s)=>Ok((s,if v6_only{IpMode::V6}else{IpMode::Dual})),Err(e) if v6_only=>Err(e),Err(_)=>Ok((UdpSocket::bind(SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(),port))?,IpMode::V4))}
}
fn local_v4(v:Ipv4Addr)->bool{let o=v.octets();v.is_private()||v.is_loopback()||v.is_link_local()||o[0]==100&&(64..=127).contains(&o[1])}
pub(crate) fn candidate_rank(a:SocketAddr)->u8{match normalize_addr(a).ip(){IpAddr::V6(v) if v.segments()[0]&0xe000==0x2000=>0,IpAddr::V4(v) if !local_v4(v)=>1,IpAddr::V4(v) if !v.is_loopback()=>2,IpAddr::V6(v) if !v.is_loopback()=>3,_=>4}}
pub(crate) fn diagnose(mode:IpMode,local:&[SocketAddr],obs:&[(SocketAddr,SocketAddr)],notes:&[String],offline:bool)->String{
    let mut parts=vec![format!("IP: {}",match mode{IpMode::Dual=>"IPv4 + IPv6 (авто)",IpMode::V4=>"IPv4",IpMode::V6=>"IPv6"})];
    if local.iter().any(|a|candidate_rank(*a)==0){parts.push("Есть глобальный IPv6 (доступность извне не проверена)".into());}
    if offline{parts.push("Без внешних сервисов: NAT не определён".into());}
    else {
        for family in [false,true] {
            let entries:Vec<_>=obs.iter().filter(|(_,a)|a.is_ipv6()==family).map(|(_,a)|*a).collect();
            if let Some(first)=entries.first(){
                let name=if family{"IPv6"}else{"IPv4"};
                parts.push(format!("{name}: внешний {first}"));
                if entries.len()>1{
                    if entries.iter().all(|a|a==first){parts.push("Отображение совпало у проверенных STUN (тип фильтрации неизвестен)".into());}
                    else{parts.push("Внешние адреса/порты различаются: возможен NAT, зависящий от назначения".into());}
                }else{parts.push("Одна STUN-точка: тип NAT не определён".into());}
                if local.contains(first){parts.push("Внешний адрес совпадает с локальным".into());}
                else if !family{parts.push("Есть трансляция адреса/порта или иной интерфейс; CGNAT не доказан".into());}
            }
        }
        if obs.is_empty(){parts.push("Нет ответа STUN; продолжаем с локальными/ручными адресами".into());}
        parts.extend(notes.iter().cloned());
    }
    parts.join("\n")
}
pub(crate) struct MappingLease{stop:Arc<AtomicBool>,worker:Option<JoinHandle<()>>}
impl MappingLease{
    pub fn start(socket:&UdpSocket,mode:IpMode,servers:&[SocketAddr])->Result<Option<Self>>{
        if servers.is_empty(){return Ok(None);}
        let s=socket.try_clone()?;let servers:Vec<_>=servers.iter().map(|a|mode.socket_addr(*a)).collect();
        let stop=Arc::new(AtomicBool::new(false));let flag=stop.clone();
        let worker=thread::Builder::new().name("pf-nat-lease".into()).spawn(move||{
            while !flag.load(Ordering::Acquire){
                thread::park_timeout(Duration::from_secs(12));
                if flag.load(Ordering::Acquire){break;}
                for a in &servers{
                    // Binding indication: outbound UDP refresh without a response queue.
                    let mut msg=[0u8;20];msg[..2].copy_from_slice(&0x0011u16.to_be_bytes());msg[4..8].copy_from_slice(&0x2112a442u32.to_be_bytes());OsRng.fill_bytes(&mut msg[8..]);let _=s.send_to(&msg,a);
                }
            }
        })?;
        Ok(Some(Self{stop,worker:Some(worker)}))
    }
}
impl Drop for MappingLease{fn drop(&mut self){self.stop.store(true,Ordering::Release);if let Some(w)=self.worker.take(){w.thread().unpark();let _=w.join();}}}
fn punch_tag(role:Role,own:&str,peer:&str)->Result<[u8;32]>{
    let a=STANDARD.decode(own)?;let b=STANDARD.decode(peer)?;
    let (sender,receiver)=if role==Role::Send{(a,b)}else{(b,a)};
    let mut material=Vec::with_capacity(64);material.extend_from_slice(&sender);material.extend_from_slice(&receiver);
    let key=blake3::derive_key("Perforator v2 UDP preflight authentication",&material);
    Ok(*blake3::keyed_hash(&key,if role==Role::Send{b"sender"}else{b"receiver"}).as_bytes())
}
pub(crate) async fn discover_peer(socket:&UdpSocket,mode:IpMode,role:Role,own:&str,peer:&str,peers:&[SocketAddr],report:&Reporter)->Result<Option<SocketAddr>>{
    let own_tag=punch_tag(role,own,peer)?;
    let opposite=if role==Role::Send{Role::Receive}else{Role::Send};
    let expected=punch_tag(opposite,peer,own)?;
    let mut packet=[0u8;40];packet[..8].copy_from_slice(b"PF2PROBE");packet[8..].copy_from_slice(&own_tag);
    socket.set_nonblocking(true)?;
    let udp=tokio::net::UdpSocket::from_std(socket.try_clone()?)?;
    let deadline=Instant::now()+Duration::from_secs(90);
    let mut grace=None;let mut learned=None;let mut targets=peers.to_vec();let mut buf=[0u8;512];
    let mut tick=tokio::time::interval(Duration::from_millis(350));tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop{
        let finish=grace.unwrap_or(deadline);
        tokio::select!{
            _=tokio::time::sleep_until(finish)=>break,
            _=tick.tick()=>{for a in &targets{let _=udp.try_send_to(&packet,mode.socket_addr(*a));}},
            received=udp.recv_from(&mut buf)=>{
                if let Ok((n,from))=received {
                    if n!=40 || &buf[..8]!=b"PF2PROBE" || !bool::from(buf[8..40].ct_eq(&expected)){continue;}
                    let from=normalize_addr(from);
                    if !valid_addr(from)||!mode.supports(from){continue;}
                    if learned.is_none(){learned=Some(from);grace=Some((Instant::now()+Duration::from_secs(3)).min(deadline));report(format!("Подтверждён UDP-адрес участника: {from}")); }
                    if !targets.contains(&from) && targets.len()<16 {targets.insert(0,from);}
                    // Periodic probes provide replies without a packet amplification loop.
                }
            }
        }
    }
    if learned.is_none(){report("UDP-проверка без ответа. Последняя попытка прямого QUIC.".into());}
    Ok(learned)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn tags_match_and_distinguish_roles(){let a=STANDARD.encode([1u8;32]);let b=STANDARD.encode([2u8;32]);assert_eq!(punch_tag(Role::Send,&a,&b).unwrap(),punch_tag(Role::Send,&a,&b).unwrap());assert_ne!(punch_tag(Role::Send,&a,&b).unwrap(),punch_tag(Role::Receive,&b,&a).unwrap());assert_ne!(punch_tag(Role::Send,&a,&b).unwrap(),punch_tag(Role::Send,&b,&a).unwrap());}
    #[test]fn mapped_address(){let a="192.0.2.1:1234".parse().unwrap();assert_eq!(normalize_addr(IpMode::Dual.socket_addr(a)),a);}
    #[test]fn diagnosis_does_not_infer_cgnat(){let a="10.0.0.1:1234".parse().unwrap();let b="192.0.2.1:4567".parse().unwrap();let s="192.0.2.2:3478".parse().unwrap();assert!(diagnose(IpMode::V4,&[a],&[(s,b)],&[],false).contains("CGNAT не доказан"));}
    #[tokio::test]async fn learns_peer_address(){
        let a=UdpSocket::bind("127.0.0.1:0").unwrap();let b=UdpSocket::bind("127.0.0.1:0").unwrap();let aa=a.local_addr().unwrap();let bb=b.local_addr().unwrap();
        let x=STANDARD.encode([1u8;32]);let y=STANDARD.encode([2u8;32]);let report=|_:String|{};
        let ap=[bb];let bp=["127.0.0.1:9".parse().unwrap()];
        let (r1,r2)=tokio::join!(discover_peer(&a,IpMode::V4,Role::Send,&x,&y,&ap,&report),discover_peer(&b,IpMode::V4,Role::Receive,&y,&x,&bp,&report));
        assert_eq!(r1.unwrap(),Some(bb));assert_eq!(r2.unwrap(),Some(aa));
    }
}

// Extrapolate only a consistent small stride from three distinct STUN destinations.
// Never guess another IP or send a broad range of probes.
pub(crate) fn predicted_candidates(obs:&[(SocketAddr,SocketAddr)])->Vec<SocketAddr>{
    let mut samples:Vec<(SocketAddr,SocketAddr)>=Vec::new();
    for &(server,mapped) in obs {
        if mapped.is_ipv4() && candidate_rank(mapped)==1 && !samples.iter().any(|(s,_)|*s==server){samples.push((server,mapped));}
    }
    if samples.len()<3{return vec![];}
    let vals:Vec<_>=samples.iter().map(|(_,a)|*a).collect();
    let last=*vals.last().unwrap();
    if vals.iter().any(|a|a.ip()!=last.ip()){return vec![];}
    let step=i32::from(vals[1].port())-i32::from(vals[0].port());
    if step==0 || step.abs()>16 || !vals.windows(2).all(|w|i32::from(w[1].port())-i32::from(w[0].port())==step){return vec![];}
    (1..=3).filter_map(|i|{let v=i32::from(last.port())+i*step;if (1024..=65535).contains(&v){Some(SocketAddr::new(last.ip(),v as u16))}else{None}}).collect()
}
pub fn scheduled_time(s:&str)->Result<Option<chrono::DateTime<chrono::Utc>>>{
    if s.trim().is_empty(){return Ok(None);}
    let naive=chrono::NaiveDateTime::parse_from_str(s.trim(),"%Y-%m-%d %H:%M").context("Время UTC: ГГГГ-ММ-ДД ЧЧ:ММ")?;
    let time=naive.and_utc();let now=chrono::Utc::now();
    ensure!(time>=now-chrono::Duration::seconds(60),"Время подключения уже прошло");
    ensure!(time<=now+chrono::Duration::hours(24),"Запланировать можно не более чем на 24 часа");
    Ok(Some(time))
}
#[cfg(test)]
mod more_tests {
    use super::*;
    #[test]fn prediction_is_bounded_and_requires_consistent_stride(){
        let samples:Vec<_>=(0..3).map(|i|(SocketAddr::new(Ipv4Addr::new(192,0,2,10+i).into(),3478),SocketAddr::new(Ipv4Addr::new(192,0,2,1).into(),40000+i as u16*2))).collect();
        assert_eq!(predicted_candidates(&samples).iter().map(|a|a.port()).collect::<Vec<_>>(),vec![40006,40008,40010]);
        assert!(predicted_candidates(&samples[..2]).is_empty());
        let mut bad=samples.clone();bad[2].1.set_port(45000);assert!(predicted_candidates(&bad).is_empty());
    }
    #[test]fn schedule_validation(){assert!(scheduled_time("").unwrap().is_none());assert!(scheduled_time("invalid").is_err());assert!(scheduled_time("2000-01-01 00:00").is_err());let later=(chrono::Utc::now()+chrono::Duration::minutes(10)).format("%Y-%m-%d %H:%M").to_string();assert!(scheduled_time(&later).unwrap().is_some());}
}
