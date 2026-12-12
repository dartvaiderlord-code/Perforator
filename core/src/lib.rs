use anyhow::{anyhow, bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::{net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket, ToSocketAddrs}, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering}}, time::Duration};
mod traversal;
pub mod progress;
pub mod storage;
mod pacing;
pub mod contacts;
pub use pacing::{SpeedMode,SpeedSettings};
mod resume;
pub mod qr;
mod router;
use traversal::*;
pub use traversal::scheduled_time;
use subtle::ConstantTimeEq;
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, time::{timeout, Instant}};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};

const SERVER_NAME: &str = "perforator.invalid";
const MAGIC: &[u8; 8] = b"PERFOR04";
const IDLE: Duration = Duration::from_secs(30);
const BUF: usize = 512 * 1024;
// Bulk transfer timeout measures absence of progress, not time to finish a block.
const DATA_STALL: Duration = Duration::from_secs(90);
const CONNECTION_IDLE: Duration = Duration::from_secs(120);
const PAUSE_CODE:u32=0x5046;
pub const DEFAULT_STUN_SERVERS:&str="stun.l.google.com:19302, stun1.l.google.com:19302, stun.sipnet.ru:3478, stun.fitauto.ru:3478";
fn effective_stun_servers(configured:&str)->&str{if configured.trim().is_empty(){DEFAULT_STUN_SERVERS}else{configured}}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="lowercase")]
pub enum Role { Send, Receive }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Invite { version: u8, role: Role, token: String, candidates: Vec<SocketAddr>, certificate: Option<String> }
pub struct Session { socket: UdpSocket, mode: IpMode, invite: Invite, secret_key: Option<Vec<u8>>, lease: Option<MappingLease>, _router: Option<router::RenewingLease>, diagnosis: String, speed: SpeedSettings, contact: Option<(PathBuf,String)>, #[cfg(target_os="android")] android_source:Option<std::fs::File>, #[cfg(test)] interrupt_after:Option<u64> }
pub type Reporter = dyn Fn(String) + Send + Sync;
fn token() -> String { let mut b=[0u8;32]; OsRng.fill_bytes(&mut b); STANDARD.encode(b) }
fn valid_addr(a: SocketAddr) -> bool {
    a.port()!=0 && !a.ip().is_unspecified() && !a.ip().is_multicast() && a.ip()!=IpAddr::V4(Ipv4Addr::BROADCAST)
        && !matches!(a.ip(), IpAddr::V6(v) if v.segments()[0] & 0xffc0 == 0xfe80)
}
fn parse_invite(s: &str) -> Result<Invite> {
    ensure!(s.len()<=16384, "Слишком большой файл соединения");
    let x:Invite=serde_json::from_str(s).context("Неверный формат приглашения")?;
    ensure!(x.version==4,"Обновите оба устройства до 0.9.0 и создайте новые приглашения.");
    ensure!(STANDARD.decode(&x.token)?.len()==32,"Некорректный ключ сеанса");
    ensure!(!x.candidates.is_empty() && x.candidates.len()<=12 && x.candidates.iter().all(|a|valid_addr(*a)),"Некорректные адреса");
    let cert=STANDARD.decode(x.certificate.as_ref().context("Нет сертификата участника")?)?;
    ensure!(!cert.is_empty()&&cert.len()<=4096,"Некорректный сертификат");
    Ok(x)
}
impl Session {
    pub fn create(role:Role, ipv6:bool, port:u16, manual:&str, stun:&str) -> Result<Self> {
        Self::create_with_router(role,ipv6,port,manual,stun,false)
    }
    pub fn create_with_router(role:Role, ipv6:bool, port:u16, manual:&str, stun:&str, open_router:bool) -> Result<Self> {
        Self::create_with_options(role,ipv6,port,manual,stun,open_router,false)
    }
    pub fn create_with_options(role:Role, ipv6:bool, port:u16, manual:&str, stun:&str, open_router:bool, predict:bool) -> Result<Self> {
        let (socket,mode)=bind_socket(ipv6,port).context("Не удалось открыть UDP-порт")?;
        let port=socket.local_addr()?.port();
        let mut candidates=Vec::new();
        let mut local=Vec::new(); let mut observations=Vec::new(); let mut servers=Vec::new(); let mut notes=Vec::new();
        for addr in manual.split(|c:char| c==',' || c==';' || c.is_whitespace()).filter(|s|!s.is_empty()) {
            let a:SocketAddr=addr.parse().context("Введите IP:порт (IPv6 в квадратных скобках)")?;
            ensure!(mode.supports(a) && valid_addr(a),"Адрес не соответствует доступному семейству IP");
            if !candidates.contains(&a) { candidates.push(a); }
        }
        if let Ok(interfaces)=if_addrs::get_if_addrs() {
            for i in interfaces { let a=SocketAddr::new(i.ip(),port); if mode.supports(a) && valid_addr(a) && !a.ip().is_loopback() && !local.contains(&a) { local.push(a); } }
        }
        // Empty means built-in defaults; non-empty is an explicit override.
        let stun_config=effective_stun_servers(stun);
        for value in stun_config.split(|c:char| c==',' || c==';' || c.is_whitespace()).filter(|s|!s.is_empty()).take(4) {
            match value.to_socket_addrs() {
                Ok(addrs)=> {
                    let addrs:Vec<_>=addrs.filter(|a| mode.supports(*a)&&valid_addr(*a)).take(1).collect();
                    if addrs.is_empty(){notes.push(format!("{value}: нет подходящего адреса"));}
                    for a in addrs {
                        if servers.contains(&a) || servers.len()>=4 {continue;}
                        match stun_binding(&socket,mode.socket_addr(a)) {
                            Ok(mapped)=>{servers.push(a);observations.push((a,mapped));if !candidates.contains(&mapped){candidates.push(mapped);}},
                            Err(_)=>notes.push(format!("{a}: STUN не ответил")),
                        }
                    }
                },
                Err(_)=>notes.push(format!("{value}: адрес не разрешён")),
            }
        }
        let mut router_lease=None;
        let mut router_note=String::new();
        if open_router && mode!=IpMode::V6 {
            match router::open(port) {
                Ok((addr,lease))=>{if !candidates.contains(&addr){candidates.push(addr);}router_note=format!("Роутер: {} → {addr} (доступность извне не подтверждена)",lease.name());router_lease=Some(router::RenewingLease::start(lease,addr)?);},
                Err(e)=>router_note=format!("Роутер: открыть UDP-порт не удалось ({e}); продолжаем прямое подключение."),
            }
        }
        for a in &local {if !candidates.contains(a){candidates.push(*a);}}
        candidates.sort_by_key(|a| candidate_rank(*a)); candidates.truncate(12);
        if predict {
            let extra=predicted_candidates(&observations);
            let mut added=0;
            for a in extra {if candidates.len()<12 && !candidates.contains(&a){candidates.push(a);added+=1;}}
            notes.push(format!("Экспериментальный прогноз: {added} дополнительных адресов (не гарантирует соединение)"));
        }
        ensure!(!candidates.is_empty(),"Не найден подходящий IP. Укажите адрес вручную.");
        let mut diagnosis=diagnose(mode,&local,&observations,&notes,stun_config.trim().is_empty());
        if !router_note.is_empty(){diagnosis.push('\n');diagnosis.push_str(&router_note);}
        let lease=MappingLease::start(&socket,mode,&servers)?;
        // Both sides have a certificate so a saved contact can reverse direction.
        let cert=rcgen::generate_simple_self_signed(vec![SERVER_NAME.into()])?;
        let (certificate,secret_key)=(Some(STANDARD.encode(cert.cert.der())),Some(cert.key_pair.serialize_der()));
        Ok(Self{socket,mode,invite:Invite{version:4,role,token:token(),candidates,certificate},secret_key,lease,_router:router_lease,diagnosis,speed:SpeedSettings::default(),contact:None,#[cfg(target_os="android")] android_source:None,#[cfg(test)] interrupt_after:None})
    }
    pub fn set_bbr(&mut self,enabled:bool){self.speed.mode=if enabled{SpeedMode::Fast}else{SpeedMode::Stable};}
    pub fn set_adaptive(&mut self,enabled:bool){if enabled{self.speed.mode=SpeedMode::Auto;}}
    pub fn set_speed(&mut self,speed:SpeedSettings)->Result<()>{speed.validate()?;self.speed=speed;Ok(())}
    pub fn diagnosis(&self)->&str { &self.diagnosis }
    pub fn configuration(&self)->Result<String>{ Ok(serde_json::to_string_pretty(&self.invite)?) }
    pub fn run(self, peer_json:&str, path:&Path, cancel:Arc<AtomicBool>, report:&Reporter)->Result<PathBuf>{
        self.run_scheduled(peer_json,path,cancel,report,"")
    }
    pub fn run_scheduled(self, peer_json:&str, path:&Path, cancel:Arc<AtomicBool>, report:&Reporter, scheduled:&str)->Result<PathBuf>{
        self.run_controlled(peer_json,path,cancel,Arc::new(AtomicBool::new(false)),report,scheduled)
    }
    pub fn run_controlled(mut self,peer_json:&str,path:&Path,cancel:Arc<AtomicBool>,pause:Arc<AtomicBool>,report:&Reporter,scheduled:&str)->Result<PathBuf>{
        let start=scheduled_time(scheduled)?;
        let peer=parse_invite(peer_json)?;
        ensure!(peer.role!=self.invite.role,"Один участник должен отправлять, другой получать");
        if let Some((book,id))=&self.contact{
            contacts::check_peer(book,id,&self.invite,&peer)?;
        }
        let mut peers:Vec<_>=peer.candidates.iter().copied().filter(|a|self.mode.supports(*a)).collect();
        if self.contact.is_none(){peers.sort_by_key(|a|candidate_rank(*a));}
        ensure!(!peers.is_empty(),"Нет совместимых IPv4/IPv6 адресов");
        report(self.diagnosis.clone());
        if let Some(start)=start {
            report(format!("Запланировано подключение: {} UTC",start.format("%Y-%m-%d %H:%M")));
            while chrono::Utc::now()<start {
                ensure!(!cancel.load(Ordering::Relaxed),"Отменено");
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        ensure!(!cancel.load(Ordering::Relaxed),"Отменено");
        if let Some(router)=&self._router {report(router.status());}
        drop(self.lease.take());
        let rt=tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
        rt.block_on(async {
            let work=self.transfer(peer,peers,path,report,pause);
            tokio::select! { result=work=>result, _=async { while !cancel.load(Ordering::Relaxed) { tokio::time::sleep(Duration::from_millis(100)).await; } }=>Err(anyhow!("Отменено")) }
        })
    }
    async fn transfer(self, peer:Invite, mut peers:Vec<SocketAddr>, path:&Path, report:&Reporter,pause:Arc<AtomicBool>)->Result<PathBuf>{
        let role=self.invite.role;
        let source=if role==Role::Send{
            #[cfg(target_os="android")]
            let prepared=if let Some(file)=self.android_source.as_ref(){resume::Source::prepare_descriptor(path,file,report).await?}else{resume::Source::prepare(path,report).await?};
            #[cfg(not(target_os="android"))]
            let prepared=resume::Source::prepare(path,report).await?;
            Some(prepared)
        }else{None};
        report(format!("Проверка {} адресов (IPv4/IPv6, до 90 секунд)…",peers.len()));
        let learned=discover_peer(&self.socket,self.mode,role,&self.invite.token,&peer.token,&peers,report).await?;
        if let Some(addr)=learned { peers.retain(|a|*a!=addr); peers.insert(0,addr); }
        // Best effort: some OSes cap socket buffers. No administrator privileges required.
        let sock=socket2::SockRef::from(&self.socket);
        let _=sock.set_recv_buffer_size(4*1024*1024);
        let _=sock.set_send_buffer_size(4*1024*1024);
        report(format!("UDP-буферы: приём {}, отправка {}; QUIC: {}",sock.recv_buffer_size().map(|n|progress::format_bytes(n as u64)).unwrap_or_else(|_|"неизвестно".into()),sock.send_buffer_size().map(|n|progress::format_bytes(n as u64)).unwrap_or_else(|_|"неизвестно".into()),self.speed.mode.label()));
        drop(sock);
        let server=if role==Role::Receive {
            let cert=CertificateDer::from(STANDARD.decode(self.invite.certificate.as_ref().unwrap())?);
            let key=PrivatePkcs8KeyDer::from(self.secret_key.unwrap());
            let mut cfg=quinn::ServerConfig::with_single_cert(vec![cert],key.into())?;
            let tr=transport(false)?; cfg.transport=Arc::new(tr); Some(cfg)
        } else {None};
        let mut endpoint=quinn::Endpoint::new(quinn::EndpointConfig::default(),server,self.socket.try_clone()?,Arc::new(quinn::TokioRuntime))?;
        let roots=if role==Role::Send{
            let mut roots=rustls::RootCertStore::empty();roots.add(CertificateDer::from(STANDARD.decode(peer.certificate.as_ref().unwrap())?))?;
            Some(Arc::new(roots))
        }else{None};
        let probe_socket=self.socket;probe_socket.set_nonblocking(true)?;
        let targets=Arc::new(std::sync::Mutex::new(peers.clone()));
        let probe_targets=targets.clone();let mode=self.mode;
        let punch=tokio::spawn(async move{
            loop{
                let list=probe_targets.lock().unwrap().clone();
                for a in list{let _=probe_socket.send_to(b"\x00PF-PUNCH-v1",mode.socket_addr(a));}
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
        });
        struct Abort(tokio::task::JoinHandle<()>);impl Drop for Abort{fn drop(&mut self){self.0.abort();}}
        let _guard=Abort(punch);
        let started=Instant::now();
        #[cfg(test)] let mut interrupt=self.interrupt_after;
        #[cfg(not(test))] let mut interrupt=None;
        let mut last_error=anyhow!("Не удалось установить соединение");
        let mut failures=0u32;
        // Retain UDP endpoint, certificate, tokens and router lease over retries.
        let mut attempt=0u32;let mut peer_paused=false;let mut peer_pause_deadline:Option<Instant>=None;
        while attempt<=12||peer_paused {
            if peer_pause_deadline.is_some_and(|deadline|Instant::now()>=deadline){bail!("Абонент не возобновил передачу за 30 минут; проверенные блоки сохранены");}
            if pause.load(Ordering::Acquire){
                report("Передача приостановлена".into());
                while pause.load(Ordering::Acquire){tokio::time::sleep(Duration::from_millis(150)).await;}
                report("Возобновление передачи…".into());attempt=0;
            }
            if attempt>0{
                let wait=(1u64<<attempt.min(3)).min(8);
                if !peer_paused{report(format!("Переподключение {attempt}/12 через {wait} с. Проверенные блоки сохранены."));}
                tokio::time::sleep(Duration::from_secs(wait)).await;
            }
            let speed=self.speed.for_attempt(failures);
            if let Some(roots)=&roots{
                let mut cfg=quinn::ClientConfig::with_root_certificates(roots.clone())?;
                cfg.transport_config(Arc::new(transport(speed.mode==SpeedMode::Fast)?));
                endpoint.set_default_client_config(cfg);
                if !peer_paused{report(format!("Режим отправки: {} · {}{}",speed.mode.label(),if speed.mode==SpeedMode::Fast{"BBR"}else{"CUBIC"},if speed.limit_mbps>0.0{format!(" · лимит {:.2} Мбит/с",speed.limit_mbps)}else{String::new()}));}
            }
            if !peer_paused{report("Установка защищённого QUIC-канала (до 30 секунд)…".into());}
            attempt=attempt.saturating_add(1);
            let (conn,mut tx,mut rx)=match connect_attempt(&endpoint,role,&self.invite,&peer,&peers).await{
                Ok(v)=>v,
                Err(e)=>{if !peer_paused{report(format!("Подключение: {e:#}"));}last_error=e;continue;}
            };
            if peer_paused{attempt=1;}peer_paused=false;peer_pause_deadline=None;
            let remote=normalize_addr(conn.remote_address());
            if valid_addr(remote)&&self.mode.supports(remote){
                peers.retain(|a|*a!=remote);peers.insert(0,remote);peers.truncate(16);
                *targets.lock().unwrap()=peers.clone();
            }
            report(format!("Прямой защищённый канал: {remote}"));
            let result={
                let work=async{
                    if let Some(source)=source.as_ref(){
                        resume::send(source,&mut tx,&mut rx,&conn,speed,failures,report).await.map(|sample|(path.to_path_buf(),sample))
                    }else{
                        resume::receive(path,&mut tx,&mut rx,&conn,&mut interrupt,report).await.map(|p|(p,None))
                    }
                };
                tokio::pin!(work);
                tokio::select!{
                    biased;
                    result=&mut work=>Some(result),
                    _=async{while !pause.load(Ordering::Acquire){tokio::time::sleep(Duration::from_millis(100)).await;}}=>None,
                }
            };
            let Some(result)=result else{
                conn.close(PAUSE_CODE.into(),b"pause");
                // Let the authenticated close reach the peer before waiting.
                // Partial data is re-read and validated on the next connection.
                attempt=0;
                report("Передача приостановлена".into());
                while pause.load(Ordering::Acquire){tokio::time::sleep(Duration::from_millis(150)).await;}
                report("Возобновление передачи…".into());
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            };
            if result.is_err()&&matches!(conn.close_reason(),Some(quinn::ConnectionError::ApplicationClosed(ref close)) if close.error_code.into_inner()==u64::from(PAUSE_CODE)){
                peer_paused=true;attempt=0;peer_pause_deadline=Some(Instant::now()+Duration::from_secs(1800));
                report("Пауза у абонента".into());
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
            let stats=conn.stats().path;
            report(format!("QUIC: RTT {:.1} мс, потеряно пакетов {}/{}, окно перегрузки {}",stats.rtt.as_secs_f64()*1000.0,stats.lost_packets,stats.sent_packets,progress::format_bytes(stats.cwnd)));
            match result{
                Ok((path,sample))=>{
                    if let Some((book,id))=&self.contact{
                        if let Err(e)=contacts::remember_success(book,id,&self.invite,&peer,remote,speed,sample){
                            report(format!("Контакты: не удалось сохранить результат ({e})"));
                        }
                    }
                    // Receiver already finished its ACK stream; allow acknowledgements
                    // to drain before closing the connection.
                    let _=timeout(Duration::from_secs(5),tx.stopped()).await;
                    conn.close(0u32.into(),b"done");
                    let _=timeout(Duration::from_secs(5),endpoint.wait_idle()).await;
                    report(format!("Сеанс завершён за {:.1} с",started.elapsed().as_secs_f64()));
                    return Ok(path);
                },
                Err(e)=>{
                    report(format!("Попытка прервана: {e:#}; QUIC: {:?}",conn.close_reason()));
                    conn.close(1u32.into(),b"retry");
                    if e.downcast_ref::<resume::Fatal>().is_some(){return Err(e);}
                    failures=failures.saturating_add(1);
                    last_error=e;
                }
            }
        }
        Err(last_error.context("Лимит переподключений исчерпан. Создайте новые приглашения и выберите тот же файл и папку для докачки"))
    }
}
async fn connect_attempt(endpoint:&quinn::Endpoint,role:Role,own:&Invite,peer:&Invite,peers:&[SocketAddr])->Result<(quinn::Connection,quinn::SendStream,quinn::RecvStream)>{
    let deadline=Instant::now()+Duration::from_secs(30);
    if role==Role::Send{
        let conn=loop{
            if Instant::now()>=deadline{bail!("Прямое соединение не установлено");}
            let mut tasks=tokio::task::JoinSet::new();
            for (i,a) in peers.iter().enumerate(){
                let ep=endpoint.clone();let addr=*a;
                tasks.spawn(async move{
                    if i>0{tokio::time::sleep(Duration::from_millis((i as u64*40).min(400))).await;}
                    let attempt=ep.connect(addr,SERVER_NAME).ok()?;
                    timeout(Duration::from_secs(5),attempt).await.ok().and_then(|r|r.ok())
                });
            }
            let mut winner=None;
            while let Some(r)=tasks.join_next().await{if let Ok(Some(c))=r{winner=Some(c);break;}}
            tasks.abort_all();if let Some(c)=winner{break c;}
            tokio::time::sleep(Duration::from_millis(300)).await;
        };
        let (mut tx,mut rx)=timeout(IDLE,conn.open_bi()).await??;
        tx.write_all(MAGIC).await?;
        tx.write_all(&STANDARD.decode(&own.token)?).await?;
        tx.write_all(&STANDARD.decode(&peer.token)?).await?;
        let mut ack=[0u8;1];timeout(IDLE,rx.read_exact(&mut ack)).await??;
        ensure!(ack==[1],"Приглашение отклонено");
        Ok((conn,tx,rx))
    }else{
        loop{
            let incoming=timeout(deadline.saturating_duration_since(Instant::now()),endpoint.accept()).await.context("Прямое соединение не установлено")?.context("Сокет закрыт")?;
            let auth=async{
                let conn=incoming.await?;let (mut tx,mut rx)=conn.accept_bi().await?;
                let mut bytes=[0u8;72];rx.read_exact(&mut bytes).await?;
                ensure!(&bytes[..8]==MAGIC&&bool::from(bytes[8..40].ct_eq(&STANDARD.decode(&peer.token)?))&&bool::from(bytes[40..72].ct_eq(&STANDARD.decode(&own.token)?)),"Неверный ключ сеанса");
                tx.write_all(&[1]).await?;
                Ok::<_,anyhow::Error>((conn,tx,rx))
            };
            if let Ok(Ok(v))=timeout(Duration::from_secs(8).min(deadline.saturating_duration_since(Instant::now())),auth).await{return Ok(v);}
            ensure!(Instant::now()<deadline,"Истекло ожидание участника");
        }
    }
}

fn transport(bbr:bool)->Result<quinn::TransportConfig>{
    let mut tr=quinn::TransportConfig::default();
    tr.max_idle_timeout(Some(CONNECTION_IDLE.try_into()?));
    tr.keep_alive_interval(Some(Duration::from_secs(5)));
    // Enough in-flight data for 100+ Mbit/s even on higher-RTT paths; bounded per connection.
    let window=if cfg!(target_os="android"){4*1024*1024u32}else{8*1024*1024u32};
    tr.stream_receive_window(window.into());
    tr.receive_window((window*2).into());
    tr.send_window(u64::from(window));
    tr.max_concurrent_bidi_streams(1u32.into());
    tr.max_concurrent_uni_streams(0u32.into());
    if bbr{tr.congestion_controller_factory(Arc::new(quinn::congestion::BbrConfig::default()));}
    Ok(tr)
}
fn safe_name(s:&str)->String {
    let s:String=s.chars().map(|c|if c.is_control() || "<>:\"/\\|?*".contains(c) {'_'}else{c}).take(100).collect();
    let s=s.trim_matches(|c|c==' '||c=='.');
    format!("PF_{}",if s.is_empty(){"file"}else{s})
}
// Quinn's write/read operations are partial. Refresh the deadline only after
// bytes actually move, rather than after a full 512 KiB buffer completes.
async fn write_data(tx:&mut quinn::SendStream,mut data:&[u8])->Result<()>{
    while !data.is_empty(){
        let n=timeout(DATA_STALL,tx.write(data)).await
            .context("Отправка: 90 с без возможности записать данные в QUIC")?
            .context("Отправка: ошибка потока QUIC")?;
        ensure!(n>0,"Отправка: поток не принимает данные");
        data=&data[n..];
    }
    Ok(())
}
async fn progress_ack(tx:&mut quinn::SendStream,done:u64)->Result<()>{
    let mut message=[0u8;9];message[0]=4;message[1..].copy_from_slice(&done.to_be_bytes());
    write_data(tx,&message).await.context("Отправка подтверждённого объёма")
}
fn verify_hash(expected:&[u8;32],actual:&blake3::Hash)->Result<()>{
    ensure!(bool::from(expected.ct_eq(actual.as_bytes())),"Контрольная сумма не совпала");Ok(())
}
fn stun_binding(socket:&UdpSocket,server:SocketAddr)->Result<SocketAddr>{
    let mut request=[0u8;20];request[..2].copy_from_slice(&1u16.to_be_bytes());request[4..8].copy_from_slice(&0x2112a442u32.to_be_bytes());OsRng.fill_bytes(&mut request[8..]);
    socket.set_read_timeout(Some(Duration::from_millis(700)))?;
    let result=(|| {let mut data=[0u8;2048];for _ in 0..3 {socket.send_to(&request,server)?;let deadline=std::time::Instant::now()+Duration::from_millis(700);while std::time::Instant::now()<deadline {match socket.recv_from(&mut data){Ok((n,from)) if normalize_addr(from)==normalize_addr(server)=>{if let Ok(a)=parse_stun(&request,&data[..n]) {return Ok(normalize_addr(a));}},Ok(_)=>{},Err(e) if matches!(e.kind(),std::io::ErrorKind::WouldBlock|std::io::ErrorKind::TimedOut)=>break,Err(e)=>return Err(e.into())}}}bail!("STUN не ответил; проверьте адрес или отключите STUN")})();socket.set_read_timeout(None)?;result
}
fn parse_stun(req:&[u8;20],data:&[u8])->Result<SocketAddr>{
    ensure!(data.len()>=20 && data[..2]==[1,1] && data[4..20]==req[4..20],"Не тот STUN ответ");let end=20+u16::from_be_bytes([data[2],data[3]]) as usize;ensure!(end<=data.len() && end%4==0,"Обрезанный STUN ответ");let mut i=20;
    while i+4<=end {let kind=u16::from_be_bytes([data[i],data[i+1]]);let len=u16::from_be_bytes([data[i+2],data[i+3]]) as usize;i+=4;ensure!(i+len<=end,"Обрезанный атрибут");let b=&data[i..i+len];if kind==0x20 && b.len()>=4 {let port=u16::from_be_bytes([b[2],b[3]])^0x2112;let ip=match (b[1],b.len()){(1,8)=>IpAddr::V4(Ipv4Addr::new(b[4]^req[4],b[5]^req[5],b[6]^req[6],b[7]^req[7])),(2,20)=>{let mut bytes=[0u8;16];for j in 0..16 {bytes[j]=b[j+4]^req[j+4];}IpAddr::V6(Ipv6Addr::from(bytes))},_=>bail!("Неверный XOR-MAPPED-ADDRESS")};let a=SocketAddr::new(ip,port);ensure!(valid_addr(a),"Неверный внешний адрес");return Ok(a);}i+=(len+3)&!3;}
    bail!("Нет XOR-MAPPED-ADDRESS")
}
#[cfg(target_os="android")]
mod android;
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn sanitizes_names(){assert_eq!(safe_name("../../CON"),"PF__.._CON");assert_eq!(safe_name("NUL"),"PF_NUL");assert!(!safe_name("a/b\\c").contains('/'));}
    #[test] fn stun_parser(){let mut req=[0;20];req[4..8].copy_from_slice(&[0x21,0x12,0xa4,0x42]);let mut reply=req.to_vec();reply[..4].copy_from_slice(&[1,1,0,12]);reply.extend_from_slice(&[0,0x20,0,8,0,1,0x32,0x9a,0xe1,0x12,0xa6,0x43]);assert_eq!(parse_stun(&req,&reply).unwrap(),"192.0.2.1:5000".parse().unwrap());assert!(parse_stun(&req,&reply[..30]).is_err());}
    #[test] fn local_transfer(){local_transfer_mode(false,false);}
    #[test] fn local_transfer_bbr(){local_transfer_mode(true,false);}
    #[test] fn local_transfer_reconnect(){local_transfer_mode(false,true);}
    fn local_transfer_mode(bbr:bool,interrupt:bool){let dir=tempfile::tempdir().unwrap();let src=dir.path().join("test.bin");let dest=dir.path().join("receive");std::fs::create_dir(&dest).unwrap();let bytes:Vec<u8>=(0..12*1024*1024+123).map(|i|(i%251) as u8).collect();std::fs::write(&src,&bytes).unwrap();let mut a=Session::create(Role::Send,false,0,"127.0.0.1:9","").unwrap();let mut b=Session::create(Role::Receive,false,0,"127.0.0.1:9","").unwrap();a.invite.candidates=vec![SocketAddr::new(Ipv4Addr::LOCALHOST.into(),a.socket.local_addr().unwrap().port())];b.invite.candidates=vec![SocketAddr::new(Ipv4Addr::LOCALHOST.into(),b.socket.local_addr().unwrap().port())];a.set_bbr(bbr);if interrupt{b.interrupt_after=Some(resume::BLOCK as u64);}let aj=a.configuration().unwrap();let bj=b.configuration().unwrap();let receiver=std::thread::spawn(move||b.run(&aj,&dest,Arc::new(AtomicBool::new(false)),&|_|{}));let events=Arc::new(std::sync::Mutex::new(Vec::<progress::Progress>::new()));let capture=events.clone();a.run(&bj,&src,Arc::new(AtomicBool::new(false)),&move|s|{if let Some(p)=progress::Progress::parse(&s){capture.lock().unwrap().push(p);}}).unwrap();let got=receiver.join().unwrap().unwrap();assert_eq!(std::fs::read(got).unwrap(),bytes);let events=events.lock().unwrap();if interrupt{assert!(events.iter().any(|p|p.text.contains("Докачка")&&p.done>=resume::BLOCK as u64));}assert!(events.iter().filter(|p|!p.verified).all(|p|p.fraction<1.0));assert!(events.last().unwrap().verified);assert_eq!(events.last().unwrap().done,bytes.len() as u64);}
}

#[cfg(test)]
mod pause_tests{
    use super::*;
    #[test]fn pause_then_resume_preserves_integrity(){
        let dir=tempfile::tempdir().unwrap();let source=dir.path().join("source.bin");let destination=dir.path().join("dst");std::fs::create_dir(&destination).unwrap();
        let bytes:Vec<u8>=(0..20*1024*1024+19).map(|n|(n%251) as u8).collect();std::fs::write(&source,&bytes).unwrap();
        let mut a=Session::create(Role::Send,false,0,"127.0.0.1:9","").unwrap();let mut b=Session::create(Role::Receive,false,0,"127.0.0.1:9","").unwrap();
        a.invite.candidates=vec![SocketAddr::new(Ipv4Addr::LOCALHOST.into(),a.socket.local_addr().unwrap().port())];
        b.invite.candidates=vec![SocketAddr::new(Ipv4Addr::LOCALHOST.into(),b.socket.local_addr().unwrap().port())];
        a.set_speed(SpeedSettings{mode:SpeedMode::Stable,limit_mbps:32.0}).unwrap();
        let aj=a.configuration().unwrap();let bj=b.configuration().unwrap();
        let pause=Arc::new(AtomicBool::new(false));let saw=Arc::new(AtomicBool::new(false));
        let recv_pause=pause.clone();let signal=saw.clone();let cb_pause=pause.clone();let once=Arc::new(AtomicBool::new(false));
        let receiver=std::thread::spawn(move||b.run_controlled(&aj,&destination,Arc::new(AtomicBool::new(false)),recv_pause,&move|s|{
            if s=="Передача приостановлена"{signal.store(true,Ordering::Release);}
            if let Some(p)=progress::Progress::parse(&s){if p.done>=resume::BLOCK as u64&&!p.verified&&!once.swap(true,Ordering::AcqRel){cb_pause.store(true,Ordering::Release);}}
        },""));
        let watch=saw.clone();
        let release=std::thread::spawn(move||{for _ in 0..200{if watch.load(Ordering::Acquire){std::thread::sleep(Duration::from_secs(2));pause.store(false,Ordering::Release);return;}std::thread::sleep(Duration::from_millis(100));}pause.store(false,Ordering::Release);});
        a.run(&bj,&source,Arc::new(AtomicBool::new(false)),&|_|{}).unwrap();release.join().unwrap();
        assert!(saw.load(Ordering::Acquire));assert_eq!(std::fs::read(receiver.join().unwrap().unwrap()).unwrap(),bytes);
    }
}

#[cfg(test)]
mod default_stun_tests{
    use super::*;
    #[test]fn builtins_include_global_and_russian_providers(){
        let list:Vec<_>=DEFAULT_STUN_SERVERS.split(',').map(str::trim).collect();
        assert_eq!(effective_stun_servers(""),DEFAULT_STUN_SERVERS);
        assert_eq!(effective_stun_servers("  "),DEFAULT_STUN_SERVERS);
        assert_eq!(effective_stun_servers("stun.custom.test:3478"),"stun.custom.test:3478");
        assert_eq!(list.len(),4);
        assert!(list.iter().any(|s|s.contains("sipnet.ru")));
        assert!(list.iter().any(|s|s.contains("fitauto.ru")));
        assert!(list.iter().any(|s|s.contains("google.com")));
    }
}
