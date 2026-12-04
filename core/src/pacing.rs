//! Optional application pacing. QUIC remains responsible for congestion control,
 //! retransmissions and encryption. This limiter never creates additional flows.
use super::*;
pub(crate) const CHUNK:usize=128*1024;
const MIN:f64=0.5;
const MAX:f64=125.0;
const PERIOD:Duration=Duration::from_secs(2);
#[derive(Debug)]
struct Controller{rate:f64,base_rtt:f64,quiet:u8}
impl Controller{
    fn new(rtt:f64)->Self{Self{rate:8.0,base_rtt:rtt.max(1.0),quiet:0}}
    fn update(&mut self,rtt:f64,loss:f64,goodput:Option<f64>){
        // Let the baseline slowly follow long-term route changes, but not short queues.
        self.base_rtt=(self.base_rtt*1.005).min(rtt.max(1.0));
        let queued=rtt>self.base_rtt*1.35+12.0;
        let severe=rtt>self.base_rtt*1.8+25.0;
        let poor=goodput.is_some_and(|v|v<self.rate*0.70);
        if severe||(queued&&(loss>0.005||poor)){
            self.rate*=0.82;self.quiet=0;
        }else if queued||loss>0.025{
            self.rate*=0.94;self.quiet=0;
        }else{
            self.quiet=self.quiet.saturating_add(1);
            // Probe only when current budget is mostly consumed; if another
            // bottleneck limits throughput, do not continuously raise the cap.
            if self.quiet>=2&&goodput.is_none_or(|v|v>=self.rate*0.80){
                self.rate+= (self.rate*0.12).clamp(0.25,4.0);self.quiet=0;
            }
        }
        self.rate=self.rate.clamp(MIN,MAX);
    }
}
pub(crate) struct Pacer{
    control:Controller,last:Instant,next:Instant,delivered:u64,sent:u64,lost:u64,started:bool
}
impl Pacer{
    pub fn new(conn:&quinn::Connection)->Self{
        let p=conn.stats().path;let now=Instant::now();
        Self{control:Controller::new(p.rtt.as_secs_f64()*1000.0),last:now,next:now,delivered:0,sent:p.sent_packets,lost:p.lost_packets,started:false}
    }
    pub async fn wait(&mut self,bytes:usize,conn:&quinn::Connection,confirmed:bool,delivered:u64,report:&Reporter){
        let now=Instant::now();
        let dt=now.duration_since(self.last);
        if dt>=PERIOD{
            let p=conn.stats().path;
            let sent=p.sent_packets.saturating_sub(self.sent);
            let lost=p.lost_packets.saturating_sub(self.lost);
            let loss=if sent==0{0.0}else{(lost as f64/sent as f64).min(1.0)};
            let goodput=(confirmed&&self.started).then(||delivered.saturating_sub(self.delivered) as f64/dt.as_secs_f64()/1e6);
            let rtt=p.rtt.as_secs_f64()*1000.0;
            // Don't interpret tiny/idle samples as congestion; retry on the next interval.
            if sent>=32{self.control.update(rtt,loss,goodput);}
            self.started=confirmed;self.last=now;self.delivered=delivered;self.sent=p.sent_packets;self.lost=p.lost_packets;
            report(format!("Адаптивный режим: лимит {:.2} МБ/с · RTT {:.0} мс · потери {:.1}%",self.control.rate,rtt,loss*100.0));
        }
        // No accumulating credit after disk stalls or QUIC backpressure.
        let start=self.next.max(Instant::now());
        tokio::time::sleep_until(start).await;
        self.next=start+Duration::from_secs_f64(bytes as f64/(self.control.rate*1e6));
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn increases_on_clear_saturated_path(){let mut c=Controller::new(30.0);for _ in 0..8{let rate=c.rate;c.update(30.0,0.0,Some(rate));}assert!(c.rate>8.0);}
    #[test]fn backs_off_on_queue_and_loss(){let mut c=Controller::new(30.0);c.update(100.0,0.03,Some(4.0));assert!(c.rate<8.0);for _ in 0..100{c.update(200.0,0.1,Some(0.0));}assert_eq!(c.rate,MIN);}
    #[test]fn does_not_raise_when_delivery_is_limited(){let mut c=Controller::new(30.0);for _ in 0..20{c.update(30.0,0.0,Some(2.0));}assert_eq!(c.rate,8.0);}
    #[test]fn max_rate_is_bounded(){let mut c=Controller::new(10.0);for _ in 0..300{let rate=c.rate;c.update(10.0,0.0,Some(rate));}assert_eq!(c.rate,MAX);}
}
