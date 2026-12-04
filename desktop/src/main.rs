#![cfg_attr(target_os="windows", windows_subsystem="windows")]
use perforator_core::{Role,Session,progress::{Progress,format_bytes}};
use eframe::egui;
use std::{path::PathBuf,sync::{Arc,atomic::{AtomicBool,Ordering},mpsc},time::Duration};
enum Event { QrRead(Result<String,String>), Prepared(Result<(Session,String),String>), Status(String), Done(String) }
struct App { progress:Option<Progress>, transferring:bool, bbr:bool, adaptive:bool, qr_texture:Option<egui::TextureHandle>, qr_visible:bool, role:Role, ipv6:bool, open_router:bool, predict:bool, scheduled:String, log:Vec<String>, port:String, manual:String, stun:String, own:String, peer:String, path:Option<PathBuf>, session:Option<Session>, status:String, busy:bool, cancel:Arc<AtomicBool>, tx:mpsc::Sender<Event>, rx:mpsc::Receiver<Event> }
impl Default for App{fn default()->Self{let(tx,rx)=mpsc::channel();Self{progress:None,transferring:false,bbr:false,adaptive:false,qr_texture:None,qr_visible:false,role:Role::Send,ipv6:false,open_router:false,predict:false,scheduled:String::new(),log:Vec::new(),port:"0".into(),manual:String::new(),stun:String::new(),own:String::new(),peer:String::new(),path:None,session:None,status:"Готово".into(),busy:false,cancel:Arc::new(AtomicBool::new(false)),tx,rx}}}
impl App {fn append_log(&mut self,s:&str){if s.starts_with("Передано:")||s.starts_with("Получено:")||s.starts_with("Адаптивный режим: лимит"){return;}if self.log.len()>=100{self.log.remove(0);}self.log.push(s.to_owned());}}
impl eframe::App for App{fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
    ctx.request_repaint_after(Duration::from_millis(if self.busy{350}else{1000}));while let Ok(ev)=self.rx.try_recv(){match ev{Event::QrRead(r)=>{self.busy=false;match r{Ok(v)=>{self.peer=v;self.status="QR прочитан. Приглашение импортировано.".into();},Err(e)=>self.status=e}},Event::Prepared(r)=>{self.busy=false;match r{Ok((s,c))=>{self.status=format!("Приглашение готово. Не закрывайте программу.\n{}",s.diagnosis());self.log.clear();self.append_log(&s.diagnosis());self.session=Some(s);self.own=c;},Err(e)=>self.status=e}},Event::Status(s)=>{if let Some(p)=Progress::parse(&s){self.progress=Some(p);}else{self.append_log(&s);self.status=s;}},Event::Done(s)=>{self.busy=false;self.transferring=false;if s.starts_with("Ошибка:"){if let Some(p)=self.progress.as_mut(){p.interrupted();}}self.append_log(&s);self.status=s;}}}
    egui::TopBottomPanel::bottom("transfer_progress").show(ctx,|ui|{
        ui.label(&self.status);
        if let Some(p)=&self.progress{
            ui.add(egui::ProgressBar::new(p.fraction).text(format!("{:.1}%",p.fraction*100.0)));
            ui.label(&p.text);
        }else if self.transferring{ui.spinner();}
        if self.transferring && ui.button("Отменить передачу").clicked(){self.cancel.store(true,Ordering::Relaxed);}
    });
    egui::CentralPanel::default().show(ctx,|ui|{egui::ScrollArea::vertical().show(ui,|ui|{
        ui.heading("Перфоратор");ui.label("Прямые зашифрованные передачи · без ретрансляторов");ui.separator();
        ui.add_enabled_ui(!self.busy,|ui|{
            let old=self.role;ui.horizontal(|ui|{ui.radio_value(&mut self.role,Role::Send,"Отправить");ui.radio_value(&mut self.role,Role::Receive,"Получить");});if old!=self.role {self.session=None;self.own.clear();self.peer.clear();self.path=None;self.progress=None;self.qr_texture=None;self.qr_visible=false;}
            ui.collapsing("Расширенные настройки сети",|ui|{ui.add_enabled_ui(self.session.is_none(),|ui|{ui.checkbox(&mut self.ipv6,"Только IPv6 (иначе IPv4 + IPv6 автоматически)");ui.checkbox(&mut self.open_router,"Разрешить открытие UDP-порта на роутере (PCP / NAT-PMP / UPnP)");ui.horizontal(|ui|{ui.label("UDP-порт (0 = автоматический)");ui.text_edit_singleline(&mut self.port);});ui.label("Дополнительные адреса IP:порт через запятую (необязательно)");ui.text_edit_singleline(&mut self.manual);ui.label("STUN: до 3 адресов host:port через запятую (необязательно; пусто = без серверов)");ui.text_edit_singleline(&mut self.stun);ui.checkbox(&mut self.predict,"Эксперимент: прогноз портов по STUN");ui.checkbox(&mut self.bbr,"BBR — экспериментальное ускорение на нестабильных сетях");ui.checkbox(&mut self.adaptive,"Адаптивная скорость (эксперимент, у отправителя)");});});
            if ui.button(if self.session.is_some(){"Создать новое приглашение"}else{"1. Создать приглашение"}).clicked(){match self.port.parse::<u16>(){Ok(port)=>{self.session=None;self.own.clear();self.progress=None;self.qr_texture=None;self.qr_visible=false;self.busy=true;let tx=self.tx.clone();let(role,v6,m,s,router,predict,bbr,adaptive)=(self.role,self.ipv6,self.manual.clone(),self.stun.clone(),self.open_router,self.predict,self.bbr,self.adaptive);std::thread::spawn(move||{let r=Session::create_with_options(role,v6,port,&m,&s,router,predict).and_then(|mut v|{v.set_bbr(bbr);v.set_adaptive(adaptive);let c=v.configuration()?;Ok((v,c))}).map_err(|e|format!("Ошибка: {e:#}"));let _=tx.send(Event::Prepared(r));});},Err(_)=>self.status="Неверный порт".into()}}
            if !self.own.is_empty(){ui.horizontal_wrapped(|ui|{
                if ui.button("Показать QR").clicked(){
                    match perforator_core::qr::render(&self.own){
                        Ok(img)=>{let size=[img.width() as usize,img.height() as usize];let rgba=image::DynamicImage::ImageLuma8(img).into_rgba8();self.qr_texture=Some(ctx.load_texture("own-qr",egui::ColorImage::from_rgba_unmultiplied(size,rgba.as_raw()),egui::TextureOptions::NEAREST));self.qr_visible=true;},
                        Err(e)=>self.status=e.to_string()
                    }
                }
                if ui.button("Сохранить QR (PNG)").clicked(){
                    if let Some(p)=rfd::FileDialog::new().add_filter("PNG",&["png"]).set_file_name("connection-qr.png").save_file(){
                        match perforator_core::qr::png(&self.own).and_then(|v|{std::fs::write(p,v)?;Ok(())}){Ok(())=>self.status="QR сохранён".into(),Err(e)=>self.status=e.to_string()}
                    }
                }
                if ui.button("Сохранить .pfor").clicked(){if let Some(p)=rfd::FileDialog::new().set_file_name("connection.pfor").save_file(){if let Err(e)=std::fs::write(p,&self.own){self.status=e.to_string();}}}if ui.button("Копировать").clicked(){ctx.copy_text(self.own.clone());}});ui.label("Не публикуйте приглашение: оно содержит ключ сеанса.");}
            ui.separator();ui.label("2. Приглашение второго устройства");
            ui.horizontal_wrapped(|ui|{
                if ui.button("Прочитать QR из изображения").clicked(){
                    if let Some(path)=rfd::FileDialog::new().add_filter("Изображение",&["png","jpg","jpeg","webp","bmp"]).pick_file(){
                        self.busy=true;let role=self.role;let tx=self.tx.clone();
                        std::thread::spawn(move||{let result=perforator_core::qr::decode_file(&path,role).map_err(|e|format!("Ошибка QR: {e:#}"));let _=tx.send(Event::QrRead(result));});
                    }
                }
                if ui.button("QR из буфера обмена").clicked(){
                    self.busy=true;let role=self.role;let tx=self.tx.clone();
                    std::thread::spawn(move||{
                        let result=(||->Result<String,String>{
                            let mut clipboard=arboard::Clipboard::new().map_err(|e|e.to_string())?;
                            let img=clipboard.get_image().map_err(|e|format!("Нет изображения в буфере: {e}"))?;
                            if img.width>8192||img.height>8192||img.width.saturating_mul(img.height)>24_000_000{return Err("Изображение слишком большое".into());}
                            let rgba=image::RgbaImage::from_raw(img.width as u32,img.height as u32,img.bytes.into_owned()).ok_or("Неверное изображение")?;
                            perforator_core::qr::decode_gray(image::DynamicImage::ImageRgba8(rgba).into_luma8(),role).map_err(|e|e.to_string())
                        })();let _=tx.send(Event::QrRead(result));
                    });
                }
            });
            if ui.button("Открыть .pfor").clicked(){if let Some(p)=rfd::FileDialog::new().pick_file(){match std::fs::metadata(&p).and_then(|m|if m.len()<=16384 {std::fs::read_to_string(p)}else{Err(std::io::Error::other("Файл слишком большой"))}){Ok(v)=>self.peer=v,Err(e)=>self.status=e.to_string()}}}egui::ScrollArea::vertical().id_salt("peer_json").max_height(90.0).show(ui,|ui|{ui.add(egui::TextEdit::multiline(&mut self.peer).desired_rows(3).hint_text("Или вставьте JSON"));});
            if ui.button(if self.role==Role::Send{"3. Выбрать файл"}else{"3. Выбрать папку для получения"}).clicked(){self.path=if self.role==Role::Send{rfd::FileDialog::new().pick_file()}else{rfd::FileDialog::new().pick_folder()};}if let Some(p)=&self.path{ui.label(p.display().to_string());if self.role==Role::Send{if let Ok(m)=std::fs::metadata(p){ui.label(format_bytes(m.len()));}}}
            ui.label("Время запуска UTC (пусто = сейчас)");ui.add(egui::TextEdit::singleline(&mut self.scheduled).hint_text("ГГГГ-ММ-ДД ЧЧ:ММ"));
            if ui.add_enabled(self.session.is_some() && self.path.is_some() && !self.peer.is_empty(),egui::Button::new("4. Подключиться")).clicked(){if let Err(e)=perforator_core::scheduled_time(&self.scheduled){self.status=e.to_string();return;}let scheduled=self.scheduled.clone();let session=self.session.take().unwrap();let path=self.path.clone().unwrap();let peer=self.peer.clone();self.own.clear();self.qr_texture=None;self.qr_visible=false;self.busy=true;self.transferring=true;self.progress=None;self.cancel=Arc::new(AtomicBool::new(false));let c=self.cancel.clone();let tx=self.tx.clone();std::thread::spawn(move||{let status=tx.clone();let r=session.run_scheduled(&peer,&path,c,&move|s|{let _=status.send(Event::Status(s));},&scheduled);let _=tx.send(Event::Done(match r{Ok(p)=>format!("Готово: {}",p.display()),Err(e)=>format!("Ошибка: {e:#}")}));});}
        });
        ui.separator();ui.collapsing("Журнал соединения (может содержать IP и имена файлов)",|ui|{if ui.button("Копировать журнал").clicked(){ctx.copy_text(self.log.join("\n"));}ui.label(self.log.join("\n"));});
    });});
    if self.qr_visible {
        let mut open=self.qr_visible;
        egui::Window::new("QR-приглашение").open(&mut open).resizable(false).show(ctx,|ui|{
            ui.label("Отсканируйте другим устройством. QR содержит секрет сеанса.");
            if let Some(tex)=&self.qr_texture {
                let side=ui.available_width().clamp(320.0,480.0);
                ui.image((tex.id(),egui::vec2(side,side)));
            }
            ui.label("Не закрывайте Перфоратор до подключения.");
        });
        self.qr_visible=open;
    }
}}
fn main()->eframe::Result {eframe::run_native("Перфоратор",eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([570.0,720.0]).with_icon(egui::IconData{rgba:include_bytes!(concat!(env!("OUT_DIR"),"/icon.rgba")).to_vec(),width:256,height:256}),..Default::default()},Box::new(|cc|{#[cfg(target_os="windows")] {if let Ok(bytes)=std::fs::read(r"C:\Windows\Fonts\segoeui.ttf"){let mut fonts=egui::FontDefinitions::default();fonts.font_data.insert("cyrillic".into(),Arc::new(egui::FontData::from_owned(bytes)));fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0,"cyrillic".into());cc.egui_ctx.set_fonts(fonts);}}Ok(Box::new(App::default()))}))}
