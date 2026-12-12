#![cfg_attr(target_os="windows", windows_subsystem="windows")]
use perforator_core::{Role,Session,SpeedMode,SpeedSettings,contacts::{self,View,Network},progress::{Progress,format_bytes}};
use eframe::egui;
mod ui_style;
use ui_style::{Page,card,primary};
use std::{path::PathBuf,sync::{Arc,atomic::{AtomicBool,Ordering},mpsc},time::Duration};
enum Event { ContactPrepared(Result<(Session,String,String,View,SpeedSettings),String>), QrRead(Result<String,String>), Prepared(Result<(Session,String),String>), Status(String), Done(String) }
struct App { connection_open:bool, light_theme:bool, pause:Arc<AtomicBool>, remote_pause:bool, pause_pending:bool, file_name:String, details_open:bool, storage_entries:Vec<perforator_core::storage::Entry>, page:Page, logo:Option<egui::TextureHandle>, storage_dir:Option<PathBuf>, network_open:bool, progress:Option<Progress>, transferring:bool, speed_mode:SpeedMode, limit:String, limit_mb:bool, book_path:Option<PathBuf>, book:Vec<View>, book_open:bool, nick:String, active_contact:Option<String>, avatars:std::collections::HashMap<String,egui::TextureHandle>, qr_texture:Option<egui::TextureHandle>, qr_visible:bool, role:Role, ipv6:bool, open_router:bool, predict:bool, scheduled:String, log:Vec<String>, port:String, manual:String, stun:String, own:String, peer:String, path:Option<PathBuf>, session:Option<Session>, status:String, busy:bool, cancel:Arc<AtomicBool>, tx:mpsc::Sender<Event>, rx:mpsc::Receiver<Event> }
impl Default for App{fn default()->Self{let(tx,rx)=mpsc::channel();Self{connection_open:false,light_theme:ui_style::load_theme(),pause:Arc::new(AtomicBool::new(false)),remote_pause:false,pause_pending:false,file_name:String::new(),details_open:false,storage_entries:Vec::new(),page:Page::Transfer,logo:None,storage_dir:None,network_open:false,progress:None,transferring:false,speed_mode:SpeedMode::Stable,limit:String::new(),limit_mb:false,book_path:dirs::data_local_dir().map(|p|p.join("Perforator").join("contacts.json")),book:Vec::new(),book_open:false,nick:String::new(),active_contact:None,avatars:std::collections::HashMap::new(),qr_texture:None,qr_visible:false,role:Role::Send,ipv6:false,open_router:false,predict:false,scheduled:String::new(),log:Vec::new(),port:"0".into(),manual:String::new(),stun:String::new(),own:String::new(),peer:String::new(),path:None,session:None,status:"Готово".into(),busy:false,cancel:Arc::new(AtomicBool::new(false)),tx,rx}}}
impl App{
    fn settings(&self)->anyhow::Result<SpeedSettings>{SpeedSettings::parse(self.speed_mode,&self.limit,self.limit_mb)}
    fn apply_settings(&mut self,s:SpeedSettings){self.speed_mode=s.mode;self.limit=if s.limit_mbps>0.0{s.limit_mbps.to_string()}else{String::new()};self.limit_mb=false;}
    fn select_speed_mode(&mut self,mode:SpeedMode){
        if self.busy{return;}
        self.speed_mode=mode;
        // Preserve the last valid limit on disk if the limit field is being edited.
        let s=self.settings().unwrap_or_else(|_|SpeedSettings{mode,limit_mbps:ui_style::load_settings().unwrap_or_default().limit_mbps});
        ui_style::save_settings(s);
    }
    fn network(&self)->Network{Network{ipv6:self.ipv6,manual:self.manual.clone(),stun:self.stun.clone(),router:self.open_router,predict:self.predict}}
    fn refresh_book(&mut self){
        if let Some(p)=&self.book_path{
            match contacts::list(p){Ok(v)=>{self.book=v;self.avatars.clear();},Err(e)=>self.status=format!("Контакты: {e:#}")}
        }else{self.status="Не найдена локальная папка контактов".into();}
    }
    fn open_contact(&mut self,id:String,best:bool){
        let Some(path)=self.book_path.clone()else{return;};
        let override_speed=if best{self.book.iter().find(|c|c.id==id).and_then(|c|c.best).map(|v|v.settings)}else{None};
        self.session=None;self.own.clear();self.peer.clear();self.active_contact=None;self.qr_texture=None;self.qr_visible=false;self.progress=None;
        self.busy=true;self.book_open=false;self.page=Page::Transfer;self.status="Открытие сохранённого контакта…".into();
        let tx=self.tx.clone();let role=self.role;
        std::thread::spawn(move||{
            let result=contacts::restore(&path,&id,role,override_speed).and_then(|(s,p,v)|{
                let own=s.configuration()?;let settings=override_speed.unwrap_or(v.speed);Ok((s,own,p,v,settings))
            }).map_err(|e|format!("Ошибка контакта: {e:#}"));
            let _=tx.send(Event::ContactPrepared(result));
        });
    }
    fn save_contact(&mut self){
        let Some(path)=self.book_path.clone()else{return;};
        let network=self.network();
        let speed=match self.settings(){Ok(v)=>v,Err(e)=>{self.status=e.to_string();return;}};
        let Some(s)=self.session.as_mut()else{self.status="Сначала создайте своё приглашение".into();return;};
        match s.set_speed(speed).and_then(|_|contacts::save(&path,s,&self.peer,&self.nick,network)){
            Ok(v)=>{self.active_contact=Some(v.id);self.status="Контакт сохранён. Второй участник также должен сохранить профиль.".into();self.refresh_book();},
            Err(e)=>self.status=format!("Ошибка контакта: {e:#}")
        }
    }
    fn contact_page(&mut self,ui:&mut egui::Ui,ctx:&egui::Context){
        let mut action:Option<(String,String)>=None;
        ui.horizontal(|ui|{ui_style::heading(ui,"Контакты");ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{if primary(ui,"+ Добавить").clicked(){self.book_open=true;}});});
        ui.add_space(12.0);
        card(ui,|ui|{
            ui.horizontal(|ui|{
                if ui.button("Отправить").clicked()&&self.role!=Role::Send{self.change_role(Role::Send);}
                if ui.button("Получить").clicked()&&self.role!=Role::Receive{self.change_role(Role::Receive);}

            });

            ui.separator();
            if self.book.is_empty(){ui.label("Контактов пока нет.");}
            ui.vertical(|ui|{
                for c in &self.book{
                    if !self.avatars.contains_key(&c.id){
                        let img=contacts::avatar_bytes(c).ok().flatten().and_then(|bytes|image::load_from_memory(&bytes).ok()).map(|v|v.into_rgba8());
                        let color=if let Some(img)=img{egui::ColorImage::from_rgba_unmultiplied([img.width() as usize,img.height() as usize],img.as_raw())}
                            else{egui::ColorImage::from_rgba_unmultiplied([256,256],include_bytes!(concat!(env!("OUT_DIR"),"/icon.rgba")))};
                        self.avatars.insert(c.id.clone(),ctx.load_texture(format!("avatar-{}",c.id),color,egui::TextureOptions::LINEAR));
                    }
                    ui.horizontal(|ui|{
                        if let Some(t)=self.avatars.get(&c.id){ui.image((t.id(),egui::vec2(52.0,52.0)));}
                        ui.vertical(|ui|{
                            ui.strong(&c.nick);
                            if let Some(v)=c.last{ui.small(format!("Последняя скорость: {:.2} МБ/с",v.mb_per_sec));}else{ui.small("Нет передач");}
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                if ui_style::action(ui,"Передача",90.0).clicked(){action=Some(("open".into(),c.id.clone()));}
                                ui.menu_button("…",|ui|{
                                    if c.best.is_some()&&ui.button("Лучшие параметры").clicked(){action=Some(("best".into(),c.id.clone()));ui.close_menu();}
                                    if ui.button("Аватар").clicked(){action=Some(("avatar".into(),c.id.clone()));ui.close_menu();}
                                    if c.avatar.is_some()&&ui.button("Сбросить аватар").clicked(){action=Some(("reset".into(),c.id.clone()));ui.close_menu();}
                                    if ui.button("Удалить").clicked(){action=Some(("delete".into(),c.id.clone()));ui.close_menu();}
                                });
                        });
                    });ui.separator();
                }
            });
        });
        if let Some((kind,id))=action{
            match kind.as_str(){
                "open"=>self.open_contact(id,false),
                "best"=>self.open_contact(id,true),
                "refresh"=>self.refresh_book(),
                _=>if let Some(path)=self.book_path.clone(){
                    let r=match kind.as_str(){
                        "avatar"=>if let Some(img)=rfd::FileDialog::new().add_filter("Изображения",&["png","jpg","jpeg","webp","bmp"]).pick_file(){contacts::set_avatar(&path,&id,Some(&img))}else{Ok(())},
                        "reset"=>contacts::set_avatar(&path,&id,None),
                        "delete"=>{if rfd::MessageDialog::new().set_title("Удалить контакт?").set_description("Профиль и его локальные ключи будут удалены из книги.").set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes{
                            if self.active_contact.as_deref()==Some(id.as_str()){self.active_contact=None;self.session=None;self.own.clear();self.peer.clear();self.qr_texture=None;self.qr_visible=false;}
                            contacts::remove(&path,&id)
                        }else{Ok(())}},
                        _=>Ok(())
                    };
                    if let Err(e)=r{self.status=format!("Контакты: {e:#}");}self.refresh_book();
                }
            }
        }
    }
    fn change_role(&mut self,role:Role){
        if self.role==role{return;}
        self.role=role;self.session=None;self.own.clear();self.peer.clear();self.path=None;self.progress=None;self.active_contact=None;self.qr_texture=None;self.qr_visible=false;
    }
    fn add_contact_window(&mut self,ctx:&egui::Context){
        if !self.book_open{return;}
        let mut open=self.book_open;let mut save=false;let mut go=false;
        egui::Window::new("Добавить контакт").open(&mut open).collapsible(false).resizable(false).show(ctx,|ui|{
            ui.label("Имя контакта");ui_style::edit(ui,&mut self.nick,false,"Например, Братишка",0.0);
            if self.session.is_some()&&!self.peer.trim().is_empty(){
                if primary(ui,"Сохранить контакт").clicked(){save=true;}
            }else{
                ui.label("Сначала создайте своё приглашение и вставьте приглашение абонента.");
                if primary(ui,"Новое подключение").clicked(){go=true;}
            }
        });
        self.book_open=open;
        if save{self.save_contact();self.book_open=false;}
        if go{self.page=Page::Transfer;self.book_open=false;self.connection_open=true;}
    }
    fn connection_window(&mut self,ctx:&egui::Context){
        if !self.connection_open{return;}
        let mut open=self.connection_open;let mut done=false;
        egui::Window::new("Новое подключение").open(&mut open).collapsible(false).default_width(510.0).show(ctx,|ui|{
        egui::ScrollArea::vertical().max_height(480.0).show(ui,|ui|{
        ui.add_enabled_ui(!self.busy,|ui|{
            ui_style::heading(ui,"Моё приглашение");
            ui_style::secondary(ui,"Создайте его и передайте абоненту через QR, файл или буфер обмена.");
            if ui.button(if self.session.is_some(){"Создать новое приглашение"}else{"Создать приглашение"}).clicked(){match self.port.parse::<u16>(){Ok(port)=>{let speed=match self.settings(){Ok(v)=>v,Err(e)=>{self.status=e.to_string();return;}};self.session=None;self.active_contact=None;self.own.clear();self.progress=None;self.qr_texture=None;self.qr_visible=false;self.busy=true;let tx=self.tx.clone();let(role,v6,m,s,router,predict)=(self.role,self.ipv6,self.manual.clone(),self.stun.clone(),self.open_router,self.predict);std::thread::spawn(move||{let r=Session::create_with_options(role,v6,port,&m,&s,router,predict).and_then(|mut v|{v.set_speed(speed)?;let c=v.configuration()?;Ok((v,c))}).map_err(|e|format!("Ошибка: {e:#}"));let _=tx.send(Event::Prepared(r));});},Err(_)=>self.status="Неверный порт".into()}}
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
            ui.add_space(14.0);ui.separator();ui_style::heading(ui,"Приглашение абонента");
            ui_style::secondary(ui,"Вставьте полученный код или импортируйте QR / файл .pfor.");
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
            if ui.button("Открыть .pfor").clicked(){if let Some(p)=rfd::FileDialog::new().pick_file(){match std::fs::metadata(&p).and_then(|m|if m.len()<=16384 {std::fs::read_to_string(p)}else{Err(std::io::Error::other("Файл слишком большой"))}){Ok(v)=>self.peer=v,Err(e)=>self.status=e.to_string()}}}egui::ScrollArea::vertical().id_salt("peer_json").max_height(90.0).show(ui,|ui|{ui_style::edit(ui,&mut self.peer,true,"Вставьте приглашение",0.0);});

            if self.session.is_some()&&!self.peer.trim().is_empty(){
                ui.add_space(12.0);ui.colored_label(ui_style::GREEN,"Оба приглашения готовы");
                ui.horizontal_wrapped(|ui|{if primary(ui,"Готово").clicked(){done=true;}if ui.button("Сохранить как контакт").clicked(){done=true;self.book_open=true;}});
            }
        });
        });
        });
        self.connection_open=open&&!done;
    }
    fn settings_page(&mut self,ui:&mut egui::Ui,ctx:&egui::Context){
        let before=self.settings().ok().map(|s|(s.mode,s.limit_mbps));
        ui_style::heading(ui,"Настройки");ui.add_space(12.0);
        card(ui,|ui|{
            ui.label(egui::RichText::new("СКОРОСТЬ ПЕРЕДАЧИ").small().color(ui_style::muted()));
            for mode in [SpeedMode::Stable,SpeedMode::Auto,SpeedMode::Fast]{
                if ui_style::speed_row(ui,mode,self.speed_mode==mode).clicked(){self.select_speed_mode(mode);}
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui|{
                ui.strong("Ограничение скорости");
                ui_style::edit(ui,&mut self.limit,false,"0",85.0);
                egui::ComboBox::from_id_salt("speed_unit").selected_text(if self.limit_mb{"МБ/с"}else{"Мбит/с"}).show_ui(ui,|ui|{
                    ui.selectable_value(&mut self.limit_mb,false,"Мбит/с");ui.selectable_value(&mut self.limit_mb,true,"МБ/с");
                });
            });
        });
        ui.add_space(12.0);
        card(ui,|ui|{
            ui.horizontal(|ui|{
                ui.strong("Оформление");
                let before=self.light_theme;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    ui.selectable_value(&mut self.light_theme,false,"Тёмная");
                    ui.selectable_value(&mut self.light_theme,true,"Светлая");
                });
                if before!=self.light_theme{ui_style::save_theme(self.light_theme);ui_style::install(ctx,self.light_theme);}
            });
            ui.separator();
            ui.horizontal(|ui|{ui.strong("Расширенные настройки сети");ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{if ui.button("Открыть").clicked(){self.network_open=true;}});});
            ui.separator();
            ui.horizontal(|ui|{ui.strong("Диагностика и журнал");ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{if ui.button("Открыть").clicked(){self.details_open=true;}});});
        });
        if let Ok(s)=self.settings(){if before!=Some((s.mode,s.limit_mbps)){ui_style::save_settings(s);}}
    }
    fn network_window(&mut self,ctx:&egui::Context){
        if !self.network_open{return;}
        let mut open=self.network_open;let mut close=false;
        egui::Window::new("Настройки сети").open(&mut open).collapsible(false).resizable(false).default_width(390.0).show(ctx,|ui|{
            ui.add_enabled_ui(!self.busy&&self.session.is_none(),|ui|{
                ui.label("Семейство IP");
                egui::ComboBox::from_id_salt("ip_mode").selected_text(if self.ipv6{"Только IPv6"}else{"IPv4 + IPv6 (авто)"}).show_ui(ui,|ui|{
                    ui.selectable_value(&mut self.ipv6,false,"IPv4 + IPv6 (авто)");ui.selectable_value(&mut self.ipv6,true,"Только IPv6");
                });
                ui.label("UDP-порт");ui_style::edit(ui,&mut self.port,false,"",0.0);
                ui.label("Дополнительные IP:порт");ui_style::edit(ui,&mut self.manual,false,"",0.0);
                ui.label("STUN-серверы (пусто — автоматически)");ui_style::edit(ui,&mut self.stun,false,"Google + SIPNET + Fitauto",0.0);
                ui.checkbox(&mut self.open_router,"Разрешить открытие порта на роутере");
                ui.checkbox(&mut self.predict,"Прогноз портов по STUN");
            });
            if primary(ui,"Сохранить").clicked(){if self.port.parse::<u16>().is_ok(){close=true;}else{self.status="Неверный UDP-порт".into();}}
        });
        self.network_open=open&&!close;
    }
    fn refresh_storage(&mut self){
        let dir=self.storage_dir.as_ref().or_else(||if self.role==Role::Receive{self.path.as_ref()}else{None});
        self.storage_entries=dir.and_then(|p|perforator_core::storage::list(p).ok()).unwrap_or_default();
    }
    fn storage_page(&mut self,ui:&mut egui::Ui){
        ui_style::heading(ui,"Хранилище");ui.add_space(12.0);
        ui.horizontal_wrapped(|ui|{
            if ui.button("Выбрать папку").clicked(){if let Some(p)=rfd::FileDialog::new().pick_folder(){self.storage_dir=Some(p);self.refresh_storage();}}
            if ui.button("Обновить").clicked(){self.refresh_storage();}
        });
        let Some(dir)=self.storage_dir.clone().or_else(||if self.role==Role::Receive{self.path.clone()}else{None})else{ui.label("Папка не выбрана");return;};
        let mut action:Option<(String,String)>=None;
        card(ui,|ui|{
            if self.storage_entries.is_empty(){ui.label("Нет файлов");}
            for item in &self.storage_entries{
                ui.horizontal(|ui|{
                    egui::Frame::new().fill(ui_style::raised()).corner_radius(8).inner_margin(12).show(ui,|ui|{ui.colored_label(ui_style::ACCENT,"▤");});
                    ui.vertical(|ui|{ui.strong(&item.title);ui.small(format!("{} · {}",format_bytes(item.bytes),if item.partial{"Незавершённый"}else{"Получен"}));});
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        if ui.button("Удалить").clicked(){action=Some(("delete".into(),item.name.clone()));}
                        if ui_style::action(ui,if item.partial{"Продолжить"}else{"Открыть"},98.0).clicked(){action=Some((if item.partial{"resume"}else{"open"}.into(),item.name.clone()));}
                    });
                });ui.separator();
            }
        });
        if let Some((kind,name))=action{
            match kind.as_str(){
                "delete"=>if rfd::MessageDialog::new().set_title("Удалить файл?").set_description(&name).set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes{
                    if let Err(e)=perforator_core::storage::delete(&dir,&name){self.status=format!("Ошибка: {e:#}");}self.refresh_storage();
                },
                "resume"=>{self.change_role(Role::Receive);self.path=Some(dir.clone());self.progress=None;self.page=Page::Transfer;self.status="Выберите контакт или обменяйтесь приглашениями для докачки".into();},
                "open"=>{
                    #[cfg(target_os="windows")]
                    if let Err(e)=std::process::Command::new("explorer.exe").arg("/select,").arg(dir.join(&name)).spawn(){self.status=e.to_string();}
                },
                _=>{}
            }
        }
    }
    fn transfer_card(&mut self,ui:&mut egui::Ui){
        let paused=self.pause.load(Ordering::Acquire);
        let verified=self.progress.as_ref().is_some_and(|p|p.verified);
        let title=if verified{"Передача завершена"}else if !self.transferring||paused||self.remote_pause{"Передача остановлена"}else{"Передача файла"};
        ui.label(egui::RichText::new(title).size(26.0).strong());
        ui.add_space(9.0);
        card(ui,|ui|{
            ui.horizontal(|ui|{
                let avatar=self.active_contact.as_ref().and_then(|id|self.avatars.get(id)).or(self.logo.as_ref());
                if let Some(t)=avatar{ui.image((t.id(),egui::vec2(48.0,48.0)));}
                ui.vertical(|ui|{
                    let nick=self.active_contact.as_ref().and_then(|id|self.book.iter().find(|c|&c.id==id)).map(|v|v.nick.as_str()).unwrap_or("Абонент");
                    ui.strong(nick);
                    ui.label(egui::RichText::new(format!("{} · {}",if self.role==Role::Send{"Отправка"}else{"Получение"},if self.file_name.is_empty(){"Файл"}else{&self.file_name})).color(ui_style::muted()));
                });
            });
            ui.add_space(12.0);
            if let Some(p)=&self.progress{
                ui.label(egui::RichText::new(format!("{:.1}%",p.fraction*100.0)).size(30.0).strong());
                ui.small(format!("{} / {}",format_bytes(p.done),format_bytes(p.total)));
                ui.add(egui::ProgressBar::new(p.fraction).fill(ui_style::ACCENT).desired_height(9.0));
                let speed=if paused||self.remote_pause||!self.transferring{0.0}else{p.mbps};
                let eta=if !self.transferring||paused||self.remote_pause||speed<=0.0||p.done>=p.total{"—".to_owned()}else{
                    let n=((p.total-p.done) as f64/(speed*1e6)).ceil() as u64;
                    if n>=3600{format!("{} ч {:02} мин",n/3600,n%3600/60)}else{format!("{} мин {:02} с",n/60,n%60)}
                };
                ui.columns(3,|cols|{
                    ui_style::stat(&mut cols[0],&format!("{speed:.2}"),"МБ/с сейчас");
                    ui_style::stat(&mut cols[1],&eta,"Осталось");
                    ui_style::stat(&mut cols[2],if verified{"Проверен"}else{"BLAKE3"},"Целостность");
                });
            }else{ui.spinner();ui.label("Подключение и подготовка файла");}
            ui.label(egui::RichText::new(self.status.lines().next().unwrap_or("")).color(ui_style::muted()));
            ui.horizontal_wrapped(|ui|{
                if self.transferring{
                    let can_pause=self.progress.as_ref().is_some_and(|p|p.done<p.total)&&!self.remote_pause&&!self.pause_pending;
                    if paused{
                        if ui.add_enabled(!self.pause_pending,egui::Button::new(egui::RichText::new("Продолжить").strong().color(egui::Color32::BLACK)).fill(ui_style::ACCENT)).clicked(){self.pause.store(false,Ordering::Release);}
                    }else if ui.add_enabled(can_pause,egui::Button::new("Пауза")).clicked(){self.pause_pending=true;self.pause.store(true,Ordering::Release);}
                    if ui.button("Отмена").clicked(){self.cancel.store(true,Ordering::Release);}
                }else{
                    if !verified&&primary(ui,"Продолжить").clicked(){
                        self.progress=None;
                        if let Some(id)=self.active_contact.clone(){self.open_contact(id,false);}
                        else{self.status="Обменяйтесь приглашениями для докачки".into();self.connection_open=true;}
                    }
                    if ui.button(if verified{"Готово"}else{"Отмена"}).clicked(){self.progress=None;}
                }
                if ui.button("Подробнее").clicked(){self.details_open=true;}
            });
        });
    }
    fn details_window(&mut self,ctx:&egui::Context){
        if !self.details_open{return;}
        egui::Window::new("Диагностика и журнал").open(&mut self.details_open).default_width(500.0).show(ctx,|ui|{
            if let Some(p)=&self.progress{ui.label(&p.text);}
            if ui.button("Копировать журнал").clicked(){ctx.copy_text(self.log.join("\n"));}
            egui::ScrollArea::vertical().max_height(320.0).show(ui,|ui|{ui.label(self.log.join("\n"));});
        });
    }
    fn append_log(&mut self,s:&str){if s.starts_with("Передано:")||s.starts_with("Получено:")||s.starts_with("Адаптивный режим: лимит"){return;}if self.log.len()>=100{self.log.remove(0);}self.log.push(s.to_owned());}}
impl eframe::App for App{fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
    ctx.request_repaint_after(Duration::from_millis(if self.busy{350}else{1000}));while let Ok(ev)=self.rx.try_recv(){match ev{Event::ContactPrepared(r)=>{self.busy=false;match r{
        Ok((s,own,peer,v,speed))=>{self.apply_settings(speed);self.ipv6=v.network.ipv6;self.manual=v.network.manual.clone();self.stun=v.network.stun.clone();self.open_router=v.network.router;self.predict=v.network.predict;self.port=v.port.to_string();self.nick=v.nick.clone();self.active_contact=Some(v.id);self.own=own;self.peer=peer;self.status=format!("Контакт готов. На втором устройстве выберите противоположную роль.\n{}",s.diagnosis());self.session=Some(s);},
        Err(e)=>self.status=e
    }},Event::QrRead(r)=>{self.busy=false;match r{Ok(v)=>{self.peer=v;self.status="QR прочитан. Приглашение импортировано.".into();},Err(e)=>self.status=e}},Event::Prepared(r)=>{self.busy=false;match r{Ok((s,c))=>{self.status=format!("Приглашение готово. Не закрывайте программу.\n{}",s.diagnosis());self.log.clear();self.append_log(&s.diagnosis());self.session=Some(s);self.own=c;},Err(e)=>self.status=e}},Event::Status(s)=>{if let Some(name)=s.strip_prefix("PF_FILE:"){self.file_name=name.trim_start_matches("PF_").into();}else if let Some(p)=Progress::parse(&s){self.progress=Some(p);}else{if s=="Передача приостановлена"{self.pause_pending=false;if let Some(p)=self.progress.as_mut(){p.interrupted();}}if s=="Пауза у абонента"{self.remote_pause=true;if let Some(p)=self.progress.as_mut(){p.interrupted();}}if s.starts_with("Прямой защищённый канал")||s.starts_with("Возобновление передачи"){self.remote_pause=false;}self.append_log(&s);self.status=s;}},Event::Done(s)=>{self.busy=false;self.transferring=false;self.pause.store(false,Ordering::Release);self.pause_pending=false;self.remote_pause=false;if s.starts_with("Ошибка:"){if let Some(p)=self.progress.as_mut(){p.interrupted();}}self.append_log(&s);self.status=s;self.refresh_book();self.refresh_storage();}}}
    if !self.busy&&self.page==Page::Transfer&&self.role==Role::Send&&self.progress.is_none(){
        if let Some(path)=ctx.input(|i|i.raw.dropped_files.iter().find_map(|f|f.path.clone().filter(|p|p.is_file()))){self.path=Some(path);}
    }
    if self.logo.is_none(){
        ui_style::install(ctx,self.light_theme);
        self.logo=Some(ctx.load_texture("brand",egui::ColorImage::from_rgba_unmultiplied([256,256],include_bytes!(concat!(env!("OUT_DIR"),"/icon.rgba"))),egui::TextureOptions::LINEAR));
        self.refresh_book();
        if let Some(v)=ui_style::load_settings(){self.apply_settings(v);}
    }
    egui::SidePanel::left("navigation").exact_width(216.0).resizable(false)
        .frame(egui::Frame::new().fill(ui_style::card_color()).inner_margin(16)).show(ctx,|ui|{
        ui.horizontal(|ui|{if let Some(t)=&self.logo{ui.image((t.id(),egui::vec2(37.0,37.0)));}ui.label(egui::RichText::new("Перфоратор").size(19.0).strong().color(ui_style::text_color()));});
        ui.add_space(25.0);
        for page in Page::ALL{
            if ui_style::nav(ui,page,self.page==page).clicked(){
                self.page=page;
                if page==Page::Contacts&&!self.busy{self.refresh_book();}if page==Page::Storage&&!self.busy{self.refresh_storage();}
            }
            ui.add_space(4.0);
        }
    });
    egui::TopBottomPanel::top("header").frame(egui::Frame::new().fill(ui_style::bg()).inner_margin(18)).show(ctx,|ui|{
        ui.horizontal(|ui|{
            ui.label(egui::RichText::new(self.page.title()).size(21.0).strong().color(ui_style::text_color()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                if let Some(mode)=ui_style::mode_picker(ui,self.speed_mode,!self.busy){self.select_speed_mode(mode);}
            });
        });
    });
    if (self.status!="Готово"&&!self.status.is_empty()&&(self.page!=Page::Transfer||(!self.transferring&&self.progress.is_none())))||(self.transferring&&self.page!=Page::Transfer){
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::new().fill(ui_style::card_color()).inner_margin(12)).show(ctx,|ui|{
            ui.label(self.status.lines().next().unwrap_or("Готово"));
            if self.transferring&&ui.button("К передаче").clicked(){self.page=Page::Transfer;}
        });
    }
    egui::CentralPanel::default().frame(egui::Frame::new().fill(ui_style::bg()).inner_margin(24)).show(ctx,|ui|{egui::ScrollArea::vertical().id_salt(self.page.title()).show(ui,|ui|{
        ui.set_width(ui.available_width());
        ui.add_space(3.0);
        match self.page{
            Page::Contacts=>{ui.add_enabled_ui(!self.busy,|ui|self.contact_page(ui,ctx));return;},
            Page::Storage=>{ui.add_enabled_ui(!self.busy,|ui|self.storage_page(ui));return;},
            Page::Settings=>{ui.add_enabled_ui(!self.busy,|ui|self.settings_page(ui,ctx));return;},
            Page::Transfer=>{}
        }
        if self.transferring||self.progress.is_some(){self.transfer_card(ui);return;}
        ui_style::heading(ui,"Новая передача");
        ui.add_space(12.0);
        card(ui,|ui|{
        ui.add_enabled_ui(!self.busy,|ui|{
            let mut role=self.role;
            ui.horizontal(|ui|{
                let width=(ui.available_width()-ui.spacing().item_spacing.x)/2.0;
                if ui_style::direction(ui,"Отправить",role==Role::Send,width).clicked(){role=Role::Send;}
                if ui_style::direction(ui,"Получить",role==Role::Receive,width).clicked(){role=Role::Receive;}
            });
            self.change_role(role);
            ui.add_space(14.0);
            ui.strong("Абонент");
            egui::Frame::new().fill(ui_style::bg()).corner_radius(10).stroke(egui::Stroke::new(1.0,ui_style::border())).inner_margin(14).show(ui,|ui|{
                ui.horizontal(|ui|{
                    if let Some(t)=&self.logo{ui.image((t.id(),egui::vec2(40.0,40.0)));}
                    ui.vertical(|ui|{
                        let nick=self.active_contact.as_ref().and_then(|id|self.book.iter().find(|c|&c.id==id)).map(|v|v.nick.as_str()).unwrap_or("Выберите абонента");
                        ui.strong(nick);
                        if self.session.is_some()&&!self.peer.trim().is_empty(){ui.colored_label(ui_style::GREEN,"Приглашения готовы");}
                    });
                });
                ui.horizontal_wrapped(|ui|{
                    if ui_style::action(ui,"Выбрать контакт",130.0).clicked(){self.refresh_book();self.page=Page::Contacts;}
                    if ui_style::action(ui,"Новое подключение",150.0).clicked(){self.connection_open=true;}
                });
            });
            ui.add_space(14.0);
            ui.strong(if self.role==Role::Send{"Файл"}else{"Папка назначения"});
            egui::Frame::new().fill(ui_style::bg()).corner_radius(10).stroke(egui::Stroke::new(1.0,ui_style::border())).inner_margin(14).show(ui,|ui|{
                ui.set_min_width(ui.available_width());
                ui.vertical_centered(|ui|{
                    ui.add_space(7.0);
                    if let Some(p)=&self.path{
                        ui.strong(p.file_name().map(|v|v.to_string_lossy().into_owned()).unwrap_or_else(||p.display().to_string()));
                        if self.role==Role::Send{if let Ok(m)=std::fs::metadata(p){ui_style::secondary(ui,&format_bytes(m.len()));}}
                    }else{
                        ui.label(egui::RichText::new(if self.role==Role::Send{"Перетащите файл сюда"}else{"Выберите папку"}).size(17.0).color(ui_style::text_color()));
                    }
                    if ui_style::action(ui,if self.role==Role::Send{"Выбрать файл"}else{"Выбрать папку"},138.0).clicked(){
                        let chosen=if self.role==Role::Send{rfd::FileDialog::new().pick_file()}else{rfd::FileDialog::new().pick_folder()};if chosen.is_some(){self.path=chosen;}
                    }
                    ui.add_space(7.0);
                });
            });
            ui.add_space(10.0);
            ui.collapsing("Запланировать передачу",|ui|{ui.label("Время UTC");ui_style::edit(ui,&mut self.scheduled,false,"ГГГГ-ММ-ДД ЧЧ:ММ",220.0);});
            ui.add_space(9.0);
            if ui.add_enabled(self.session.is_some() && self.path.is_some() && !self.peer.is_empty(),egui::Button::new(egui::RichText::new("Подключиться").size(15.0).color(egui::Color32::BLACK).strong()).fill(ui_style::ACCENT).min_size(egui::vec2(168.0,44.0))).clicked(){if let Err(e)=perforator_core::scheduled_time(&self.scheduled){self.status=e.to_string();return;}let speed=match self.settings(){Ok(v)=>v,Err(e)=>{self.status=e.to_string();return;}};let scheduled=self.scheduled.clone();let mut session=self.session.take().unwrap();if let Err(e)=session.set_speed(speed){self.status=e.to_string();return;}let path=self.path.clone().unwrap();let peer=self.peer.clone();self.own.clear();self.qr_texture=None;self.qr_visible=false;self.busy=true;self.transferring=true;self.progress=None;self.remote_pause=false;self.pause_pending=false;self.file_name=if self.role==Role::Send{path.file_name().map(|s|s.to_string_lossy().into_owned()).unwrap_or_default()}else{String::new()};if self.role==Role::Receive{self.storage_dir=Some(path.clone());}self.cancel=Arc::new(AtomicBool::new(false));self.pause=Arc::new(AtomicBool::new(false));let c=self.cancel.clone();let pause=self.pause.clone();let tx=self.tx.clone();std::thread::spawn(move||{let status=tx.clone();let r=session.run_controlled(&peer,&path,c,pause,&move|s|{let _=status.send(Event::Status(s));},&scheduled);let _=tx.send(Event::Done(match r{Ok(p)=>format!("Готово: {}",p.display()),Err(e)=>format!("Ошибка: {e:#}")}));});}
        });});
    });});
    if !self.busy{self.add_contact_window(ctx);}
    self.connection_window(ctx);
    self.network_window(ctx);
    self.details_window(ctx);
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
fn main()->eframe::Result {eframe::run_native("Перфоратор",eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1060.0,700.0]).with_min_inner_size([680.0,480.0]).with_icon(egui::IconData{rgba:include_bytes!(concat!(env!("OUT_DIR"),"/icon.rgba")).to_vec(),width:256,height:256}),..Default::default()},Box::new(|cc|{ui_style::install(&cc.egui_ctx,ui_style::load_theme());#[cfg(target_os="windows")] {if let Ok(bytes)=std::fs::read(r"C:\Windows\Fonts\segoeui.ttf"){let mut fonts=egui::FontDefinitions::default();fonts.font_data.insert("cyrillic".into(),Arc::new(egui::FontData::from_owned(bytes)));fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0,"cyrillic".into());cc.egui_ctx.set_fonts(fonts);}}Ok(Box::new(App::default()))}))}
