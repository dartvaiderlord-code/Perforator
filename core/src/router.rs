//! Optional local router mapping only; no external discovery or relay.
use super::*;
use std::net::SocketAddrV4;
use igd_next::{Gateway,PortMappingProtocol};
const LIFETIME:u32=7200;
pub(crate) enum PortLease {
    Pcp{socket:UdpSocket,request:[u8;60],lifetime:u32},
    Pmp{socket:UdpSocket,request:[u8;12],lifetime:u32},
    Upnp{gateway:Gateway,port:u16,local:SocketAddr},
}
impl PortLease {
    pub fn name(&self)->&'static str{match self{Self::Pcp{..}=>"PCP",Self::Pmp{..}=>"NAT-PMP",Self::Upnp{..}=>"UPnP"}}
}
impl Drop for PortLease {
    fn drop(&mut self){
        match self {
            Self::Pcp{socket,request,..}=>{request[4..8].fill(0);let _=socket.send(request);},
            Self::Pmp{socket,request,..}=>{request[8..12].fill(0);let _=socket.send(request);},
            Self::Upnp{gateway,port,..}=>{let _=gateway.remove_port(PortMappingProtocol::UDP,*port);},
        }
    }
}
fn control(gw:Ipv4Addr)->Result<UdpSocket>{
    let s=UdpSocket::bind("0.0.0.0:0")?;
    s.connect(SocketAddrV4::new(gw,5351))?;
    s.set_read_timeout(Some(Duration::from_millis(650)))?;
    s.set_write_timeout(Some(Duration::from_millis(650)))?;
    Ok(s)
}
fn exchange(s:&UdpSocket,req:&[u8],buf:&mut[u8],matches:impl Fn(&[u8])->bool)->Result<usize>{
    for _ in 0..2 {
        s.send(req)?;
        let until=std::time::Instant::now()+Duration::from_millis(650);
        while std::time::Instant::now()<until {
            match s.recv(buf){
                Ok(n) if matches(&buf[..n])=>return Ok(n),
                Ok(_)=>{},
                Err(e) if matches!(e.kind(),std::io::ErrorKind::WouldBlock|std::io::ErrorKind::TimedOut)=>break,
                Err(e)=>return Err(e.into()),
            }
        }
    }
    bail!("нет ответа маршрутизатора")
}
fn pcp_request(local:Ipv4Addr,port:u16,nonce:[u8;12])->[u8;60]{
    let mut m=[0;60];m[0]=2;m[1]=1;m[4..8].copy_from_slice(&LIFETIME.to_be_bytes());
    m[8..24].copy_from_slice(&local.to_ipv6_mapped().octets());m[24..36].copy_from_slice(&nonce);
    m[36]=17;m[40..42].copy_from_slice(&port.to_be_bytes());m[42..44].copy_from_slice(&port.to_be_bytes());m
}
fn pcp_reply(req:&[u8;60],b:&[u8])->Result<SocketAddr>{
    ensure!(b.len()>=60 && b[0]==2 && b[1]==129 && b[3]==0,"PCP: отказ");
    ensure!(b[24..36]==req[24..36] && b[36]==17 && b[40..42]==req[40..42],"PCP: неверный ответ");
    ensure!(u32::from_be_bytes(b[4..8].try_into()?)>0,"PCP: нулевой срок");
    let ip=Ipv6Addr::from(<[u8;16]>::try_from(&b[44..60])?);let ip=ip.to_ipv4_mapped().context("PCP: не IPv4")?;
    let a=SocketAddr::new(ip.into(),u16::from_be_bytes([b[42],b[43]]));ensure!(valid_addr(a),"PCP: неверный адрес");Ok(a)
}
fn pcp(gw:Ipv4Addr,port:u16)->Result<(SocketAddr,PortLease)>{
    let socket=control(gw)?;let local=match socket.local_addr()?.ip(){IpAddr::V4(v)=>v,_=>bail!("нет IPv4")};
    let mut nonce=[0u8;12];OsRng.fill_bytes(&mut nonce);let mut request=pcp_request(local,port,nonce);
    let mut b=[0;256];let n=exchange(&socket,&request,&mut b,|v|v.len()>=24 && v[0]==2 && v[1]==129)?;
    let a=pcp_reply(&request,&b[..n])?;request[42..44].copy_from_slice(&a.port().to_be_bytes());request[44..60].copy_from_slice(&match a.ip(){IpAddr::V4(v)=>v.to_ipv6_mapped().octets(),_=>unreachable!()});
    Ok((a,PortLease::Pcp{socket,request,lifetime:u32::from_be_bytes(b[4..8].try_into()?)}))
}
fn pmp(gw:Ipv4Addr,port:u16)->Result<(SocketAddr,PortLease)>{
    let socket=control(gw)?;let mut b=[0;64];
    let n=exchange(&socket,&[0,0],&mut b,|v|v.len()>=8 && v[0]==0 && v[1]==128)?;
    ensure!(n>=12 && b[2..4]==[0,0],"NAT-PMP: внешний IP недоступен");
    let ip=Ipv4Addr::new(b[8],b[9],b[10],b[11]);let mut request=[0;12];request[1]=1;request[4..6].copy_from_slice(&port.to_be_bytes());request[6..8].copy_from_slice(&port.to_be_bytes());request[8..12].copy_from_slice(&LIFETIME.to_be_bytes());
    let n=exchange(&socket,&request,&mut b,|v|v.len()>=8 && v[0]==0 && v[1]==129)?;
    ensure!(n>=16 && b[2..4]==[0,0] && b[8..10]==request[4..6] && u32::from_be_bytes(b[12..16].try_into()?)>0,"NAT-PMP: отказ");
    let a=SocketAddr::new(ip.into(),u16::from_be_bytes([b[10],b[11]]));ensure!(valid_addr(a),"NAT-PMP: неверный адрес");
    request[6..8].copy_from_slice(&a.port().to_be_bytes());Ok((a,PortLease::Pmp{socket,request,lifetime:u32::from_be_bytes(b[12..16].try_into()?)}))
}
fn upnp(port:u16)->Result<(SocketAddr,PortLease)>{
    let gateway=igd_next::search_gateway(igd_next::SearchOptions{timeout:Some(Duration::from_secs(3)),single_search_timeout:Some(Duration::from_secs(2)),..Default::default()})?;
    let route=UdpSocket::bind("0.0.0.0:0")?;route.connect(gateway.addr)?;
    let local=SocketAddr::new(route.local_addr()?.ip(),port);
    let a=gateway.get_any_address(PortMappingProtocol::UDP,local,LIFETIME,"Perforator P2P")?;
    let lease=PortLease::Upnp{gateway,port:a.port(),local};ensure!(valid_addr(a)&&a.is_ipv4(),"UPnP: неверный IPv4");Ok((a,lease))
}
pub(crate) fn open(port:u16)->Result<(SocketAddr,PortLease)>{
    if let Ok(gateways)=getifs::gateway_ipv4_addrs(){
        for g in gateways.iter().take(2){
            let ip=g.addr();
            if !valid_addr(SocketAddr::new(ip.into(),5351))||ip.is_loopback(){continue;}
            if let Ok(v)=pcp(ip,port){return Ok(v);}
            if let Ok(v)=pmp(ip,port){return Ok(v);}
        }
    }
    upnp(port)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn pcp_validates_nonce_and_lifetime(){
        let req=pcp_request(Ipv4Addr::new(192,168,1,2),12345,[7;12]);let mut res=req;res[1]=129;res[42..44].copy_from_slice(&54321u16.to_be_bytes());res[44..60].copy_from_slice(&Ipv4Addr::new(192,0,2,1).to_ipv6_mapped().octets());
        assert_eq!(pcp_reply(&req,&res).unwrap(),"192.0.2.1:54321".parse().unwrap());res[24]^=1;assert!(pcp_reply(&req,&res).is_err());res[24]^=1;res[4..8].fill(0);assert!(pcp_reply(&req,&res).is_err());
    }
}

// Keep a successful mapping alive while the invitation or transfer is active.
impl PortLease {
    fn interval(&self)->Duration {
        let secs=match self{Self::Pcp{lifetime,..}|Self::Pmp{lifetime,..}=>*lifetime,Self::Upnp{..}=>LIFETIME};
        Duration::from_secs(u64::from((secs/2).clamp(1,1800)))
    }
    fn renew(&mut self,expected:SocketAddr)->Result<()> {
        match self {
            Self::Pcp{socket,request,lifetime}=>{
                let mut b=[0;256];let n=exchange(socket,request,&mut b,|v|v.len()>=24&&v[0]==2&&v[1]==129)?;
                let a=pcp_reply(request,&b[..n])?;
                ensure!(a==expected,"PCP: внешний адрес изменился, создайте новое приглашение");
                *lifetime=u32::from_be_bytes(b[4..8].try_into()?);
            },
            Self::Pmp{socket,request,lifetime}=>{
                let mut b=[0;64];
                let n=exchange(socket,&[0,0],&mut b,|v|v.len()>=8&&v[0]==0&&v[1]==128)?;
                ensure!(n>=12&&b[2..4]==[0,0],"NAT-PMP: внешний IP недоступен");
                ensure!(IpAddr::V4(Ipv4Addr::new(b[8],b[9],b[10],b[11]))==expected.ip(),"NAT-PMP: внешний IP изменился");
                let n=exchange(socket,request,&mut b,|v|v.len()>=8&&v[0]==0&&v[1]==129)?;
                ensure!(n>=16&&b[2..4]==[0,0]&&b[8..10]==request[4..6],"NAT-PMP: отказ");
                ensure!(u16::from_be_bytes([b[10],b[11]])==expected.port(),"NAT-PMP: внешний порт изменился");
                *lifetime=u32::from_be_bytes(b[12..16].try_into()?);ensure!(*lifetime>0,"NAT-PMP: нулевой срок");
            },
            Self::Upnp{gateway,port,local}=>{
                ensure!(IpAddr::from(gateway.get_external_ip()?)==expected.ip(),"UPnP: внешний IP изменился");
                gateway.add_port(PortMappingProtocol::UDP,*port,*local,LIFETIME,"Perforator P2P")?;
            },
        }
        Ok(())
    }
}
pub(crate) struct RenewingLease {
    stop:Arc<AtomicBool>,worker:Option<std::thread::JoinHandle<()>>,status:Arc<std::sync::Mutex<String>>
}
impl RenewingLease {
    pub fn start(mut lease:PortLease,addr:SocketAddr)->Result<Self>{
        let stop=Arc::new(AtomicBool::new(false));let flag=stop.clone();
        let status=Arc::new(std::sync::Mutex::new(format!("Роутер: {} — сопоставление создано",lease.name())));
        let state=status.clone();
        let worker=std::thread::Builder::new().name("pf-router-lease".into()).spawn(move||{
            let mut delay=lease.interval();
            loop {
                std::thread::park_timeout(delay);
                if flag.load(Ordering::Acquire){break;}
                match lease.renew(addr){
                    Ok(())=>{delay=lease.interval();*state.lock().unwrap()=format!("Роутер: {} — сопоставление продлено",lease.name());},
                    Err(e)=>{delay=Duration::from_secs(15);*state.lock().unwrap()=format!("Роутер: ошибка продления ({e:#}); возможно нужно новое приглашение");}
                }
            }
            // Drop sends a best-effort deletion.
            drop(lease);
        })?;
        Ok(Self{stop,worker:Some(worker),status})
    }
    pub fn status(&self)->String{self.status.lock().unwrap().clone()}
}
impl Drop for RenewingLease{
    fn drop(&mut self){self.stop.store(true,Ordering::Release);if let Some(w)=self.worker.take(){w.thread().unpark();/* cleanup on worker, do not block UI */}}
}
