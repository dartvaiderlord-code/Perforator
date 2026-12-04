use super::*;
const PREFIX:&str="PF_PROGRESS:";
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Progress {
    pub done:u64,pub total:u64,pub mbps:f64,pub average_mbps:f64,pub fraction:f32,pub verified:bool,pub text:String
}
impl Progress {
    pub fn parse(s:&str)->Option<Self>{serde_json::from_str(s.strip_prefix(PREFIX)?).ok()}
    pub fn interrupted(&mut self){if !self.verified{self.mbps=0.0;self.text=format!("Передача остановлена\n{} / {} · {:.1}%\nСредняя до остановки: {:.2} МБ/с",format_bytes(self.done),format_bytes(self.total),self.fraction*100.0,self.average_mbps);}}
    pub fn is_event(s:&str)->bool{s.starts_with(PREFIX)}
    fn report(&self,report:&Reporter){if let Ok(s)=serde_json::to_string(self){report(format!("{PREFIX}{s}"));}}
}
pub fn format_bytes(n:u64)->String{
    if n>=1_000_000_000{format!("{:.2} ГБ",n as f64/1e9)}
    else if n>=1_000_000{format!("{:.2} МБ",n as f64/1e6)}
    else if n>=1000{format!("{:.1} КБ",n as f64/1000.0)}
    else{format!("{n} Б")}
}
fn eta(seconds:f64)->String{
    if !seconds.is_finite()||seconds>86400.0*365.0{return "—".into();}
    let n=seconds.ceil().max(0.0) as u64;
    if n>=3600{format!("{} ч {:02} мин",n/3600,n%3600/60)}
    else if n>=60{format!("{} мин {:02} с",n/60,n%60)}
    else{format!("{n} с")}
}
const WINDOW:Duration=Duration::from_secs(10);
const UPDATE:Duration=Duration::from_millis(500);
struct History{start:Instant,initial:u64,samples:std::collections::VecDeque<(Instant,u64)>}
impl History{
    fn new(start:Instant)->Self{Self::at(start,0)}
    fn at(start:Instant,initial:u64)->Self{let mut samples=std::collections::VecDeque::new();samples.push_back((start,initial));Self{start,initial,samples}}
    fn observe(&mut self,now:Instant,done:u64)->(f64,f64){
        if let Some(last)=self.samples.back_mut(){
            if last.0==now{last.1=done;}else{self.samples.push_back((now,done));}
        }
        let cutoff=now.checked_sub(WINDOW).unwrap_or(self.start).max(self.start);
        while self.samples.len()>2&&self.samples[1].0<=cutoff{self.samples.pop_front();}
        let (first_t,first_b)=self.samples[0];
        let baseline=if first_t<cutoff&&self.samples.len()>1{
            let (t,b)=self.samples[1];let dt=t.duration_since(first_t).as_secs_f64();
            first_b as f64+(b.saturating_sub(first_b) as f64)*(cutoff.duration_since(first_t).as_secs_f64()/dt.max(0.000001)).clamp(0.0,1.0)
        }else{first_b as f64};
        let elapsed=now.duration_since(cutoff).as_secs_f64();
        let total_elapsed=now.duration_since(self.start).as_secs_f64();
        let recent=if elapsed>=0.05{(done as f64-baseline).max(0.0)/elapsed/1e6}else{0.0};
        let average=if total_elapsed>=0.05{done.saturating_sub(self.initial) as f64/total_elapsed/1e6}else{0.0};
        (recent,average)
    }
}
pub(crate) struct Meter{total:u64,last:Instant,history:History}
impl Meter{
    pub fn new(total:u64)->Self{Self::new_at(total,0)}
    pub fn new_at(total:u64,offset:u64)->Self{let now=Instant::now();Self{total,last:now,history:History::at(now,offset)}}
    pub fn due(&self)->bool{self.last.elapsed()>=UPDATE}
    pub fn next_update(&self)->Instant{self.last+UPDATE}
    pub fn emit(&mut self,done:u64,stage:&str,verified:bool,report:&Reporter){
        let now=Instant::now();let (speed,average)=self.history.observe(now,done);
        self.last=now;
        let fraction=if verified{1.0}else if self.total==0{0.0}else{(done as f64/self.total as f64).clamp(0.0,0.999) as f32};
        let remain=if done>=self.total||speed<=0.0{"—".into()}else{eta((self.total-done) as f64/(speed*1e6))};
        let text=format!("{stage}\n{} / {} · {:.1}%\nЗа 10 с: {:.2} МБ/с · За попытку: {:.2} МБ/с\nОсталось: {remain}",format_bytes(done),format_bytes(self.total),fraction*100.0,speed,average);
        Progress{done,total:self.total,mbps:speed,average_mbps:average,fraction,verified,text}.report(report);
    }
    pub fn complete(total:u64,started:Instant,report:&Reporter){Self::complete_from(total,0,started,report);}
    pub fn complete_from(total:u64,offset:u64,started:Instant,report:&Reporter){
        let seconds=started.elapsed().as_secs_f64().max(0.001);
        let speed=total.saturating_sub(offset) as f64/seconds/1e6;
        let text=format!("Целостность подтверждена BLAKE3\n{} / {} · 100%\nСредняя скорость за попытку: {:.2} МБ/с\nВремя передачи и проверки: {}",format_bytes(total),format_bytes(total),speed,eta(seconds));
        Progress{done:total,total,mbps:speed,average_mbps:speed,fraction:1.0,verified:true,text}.report(report);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn units_and_completion(){assert_eq!(format_bytes(1_000_000_000),"1.00 ГБ");assert_eq!(format_bytes(1_250_000),"1.25 МБ");let got=Arc::new(std::sync::Mutex::new(Vec::new()));let capture=got.clone();let mut m=Meter::new(100);let cb=move|s:String|capture.lock().unwrap().push(Progress::parse(&s).unwrap());m.emit(100,"test",false,&cb);Meter::complete(100,Instant::now(),&cb);let v=got.lock().unwrap();assert!(v[0].fraction<1.0);assert!(v[1].verified);assert_eq!(v[1].fraction,1.0);}
}

#[cfg(test)]
mod rolling_tests{
    use super::*;
    #[test]fn weighted_window_and_stall(){
        let start=Instant::now();let mut h=History::new(start);
        h.observe(start+Duration::from_secs(2),20_000_000);
        h.observe(start+Duration::from_secs(5),20_000_000);
        let (recent,average)=h.observe(start+Duration::from_secs(12),40_000_000);
        assert!((recent-2.0).abs()<0.00001);assert!((average-40.0/12.0).abs()<0.00001);
        let (recent,average)=h.observe(start+Duration::from_secs(22),40_000_000);
        assert_eq!(recent,0.0);assert!((average-40.0/22.0).abs()<0.00001);
    }
}
