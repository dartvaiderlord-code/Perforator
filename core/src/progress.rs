use super::*;
const PREFIX:&str="PF_PROGRESS:";
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Progress {
    pub done:u64,pub total:u64,pub mbps:f64,pub fraction:f32,pub verified:bool,pub text:String
}
impl Progress {
    pub fn parse(s:&str)->Option<Self>{serde_json::from_str(s.strip_prefix(PREFIX)?).ok()}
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
pub(crate) struct Meter{total:u64,last:Instant,last_done:u64,speed:f64}
impl Meter{
    pub fn new(total:u64)->Self{Self{total,last:Instant::now(),last_done:0,speed:0.0}}
    pub fn due(&self)->bool{self.last.elapsed()>=Duration::from_millis(500)}
    pub fn emit(&mut self,done:u64,stage:&str,verified:bool,report:&Reporter){
        let dt=self.last.elapsed().as_secs_f64();
        if dt>=0.05&&done>=self.last_done{
            let current=(done-self.last_done) as f64/dt/1e6;
            self.speed=if self.speed==0.0{current}else{0.35*current+0.65*self.speed};
        }
        self.last=Instant::now();self.last_done=done;
        let fraction=if verified{1.0}else if self.total==0{0.0}else{(done as f64/self.total as f64).clamp(0.0,0.999) as f32};
        let remain=if done>=self.total||self.speed<=0.0{"—".into()}else{eta((self.total-done) as f64/(self.speed*1e6))};
        let text=format!("{stage}\n{} / {} · {:.1}%\n{:.2} МБ/с · Осталось: {remain}",format_bytes(done),format_bytes(self.total),fraction*100.0,self.speed);
        Progress{done,total:self.total,mbps:self.speed,fraction,verified,text}.report(report);
    }
    pub fn complete(total:u64,started:Instant,report:&Reporter){
        let speed=total as f64/started.elapsed().as_secs_f64().max(0.001)/1e6;
        let text=format!("Целостность подтверждена BLAKE3\n{} / {} · 100%\nСредняя скорость: {:.2} МБ/с",format_bytes(total),format_bytes(total),speed);
        Progress{done:total,total,mbps:speed,fraction:1.0,verified:true,text}.report(report);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn units_and_completion(){assert_eq!(format_bytes(1_000_000_000),"1.00 ГБ");assert_eq!(format_bytes(1_250_000),"1.25 МБ");let got=Arc::new(std::sync::Mutex::new(Vec::new()));let capture=got.clone();let mut m=Meter::new(100);let cb=move|s:String|capture.lock().unwrap().push(Progress::parse(&s).unwrap());m.emit(100,"test",false,&cb);Meter::complete(100,Instant::now(),&cb);let v=got.lock().unwrap();assert!(v[0].fraction<1.0);assert!(v[1].verified);assert_eq!(v[1].fraction,1.0);}
}
