use eframe::egui::{self,Color32,Stroke,Vec2,Pos2};
use perforator_core::SpeedMode;
pub const BG:Color32=Color32::from_rgb(18,19,21);
pub const CARD:Color32=Color32::from_rgb(27,29,32);
pub const RAISED:Color32=Color32::from_rgb(35,39,43);
pub const BORDER:Color32=Color32::from_rgb(53,57,62);
pub const ACCENT:Color32=Color32::from_rgb(255,174,77);
pub const MUTED:Color32=Color32::from_rgb(159,168,178);
pub const GREEN:Color32=Color32::from_rgb(112,205,166);
#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Page{Transfer,Contacts,Storage,Settings}
impl Page{
    pub const ALL:[Self;4]=[Self::Transfer,Self::Contacts,Self::Storage,Self::Settings];
    pub fn title(self)->&'static str{match self{Self::Transfer=>"Передача",Self::Contacts=>"Контакты",Self::Storage=>"Хранилище",Self::Settings=>"Настройки"}}
}
pub fn mode_name(mode:SpeedMode)->&'static str{match mode{SpeedMode::Stable=>"Стабильный",SpeedMode::Auto=>"Автоматический",SpeedMode::Fast=>"Максимальная скорость"}}
pub fn install(ctx:&egui::Context){
    let mut style=(*ctx.style()).clone();
    let mut v=egui::Visuals::dark();
    v.panel_fill=BG;v.window_fill=CARD;v.extreme_bg_color=BG;v.faint_bg_color=RAISED;
    v.override_text_color=Some(Color32::from_rgb(235,237,240));
    v.selection.bg_fill=Color32::from_rgb(85,60,34);v.selection.stroke=Stroke::new(1.0,ACCENT);
    v.window_corner_radius=egui::CornerRadius::same(12);
    v.window_stroke=Stroke::new(1.0,BORDER);
    for widget in [&mut v.widgets.inactive,&mut v.widgets.hovered,&mut v.widgets.active,&mut v.widgets.open,&mut v.widgets.noninteractive]{
        widget.corner_radius=egui::CornerRadius::same(8);
        widget.bg_stroke=Stroke::new(1.0,BORDER);
    }
    v.widgets.inactive.bg_fill=RAISED;v.widgets.inactive.weak_bg_fill=RAISED;
    v.widgets.hovered.bg_fill=Color32::from_rgb(47,51,57);v.widgets.hovered.weak_bg_fill=v.widgets.hovered.bg_fill;
    v.widgets.active.bg_fill=Color32::from_rgb(66,54,43);v.widgets.active.weak_bg_fill=v.widgets.active.bg_fill;
    style.visuals=v;
    style.spacing.item_spacing=Vec2::new(9.0,9.0);style.spacing.button_padding=Vec2::new(12.0,7.0);
    style.spacing.interact_size.y=34.0;
    ctx.set_style(style);
}
pub fn card<R>(ui:&mut egui::Ui,add:impl FnOnce(&mut egui::Ui)->R)->R{
    egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0,BORDER)).corner_radius(12).inner_margin(18).show(ui,|ui|{ui.set_min_width(ui.available_width());add(ui)}).inner
}
pub fn primary(ui:&mut egui::Ui,text:&str)->egui::Response{
    ui.add(egui::Button::new(egui::RichText::new(text).strong().color(Color32::BLACK)).fill(ACCENT).stroke(Stroke::NONE))
}
pub fn nav(ui:&mut egui::Ui,page:Page,selected:bool)->egui::Response{
    let (rect,response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),43.0),egui::Sense::click());
    if selected||response.hovered(){ui.painter().rect_filled(rect,8,RAISED);}
    let c=if selected{ACCENT}else{MUTED};
    let center=Pos2::new(rect.left()+19.0,rect.center().y);
    let p=ui.painter();
    let at=|x:f32,y:f32|center+Vec2::new(x,y);
    let s=Stroke::new(1.5,c);
    let line=|a:(f32,f32),b:(f32,f32)|{p.line_segment([at(a.0,a.1),at(b.0,b.1)],s);};
    match page{
        Page::Transfer=>{line((-7.,-4.),(7.,-4.));line((3.,-8.),(7.,-4.));line((3.,0.),(7.,-4.));line((7.,4.),(-7.,4.));line((-3.,0.),(-7.,4.));line((-3.,8.),(-7.,4.));},
        Page::Contacts=>{p.circle_stroke(at(-3.,-4.),3.2,s);p.circle_stroke(at(5.,-3.),2.5,s);p.line_segment([at(-9.,8.),at(-8.,3.)],s);p.line_segment([at(-8.,3.),at(2.,3.)],s);line((2.,3.),(3.,8.));line((6.,3.),(9.,7.));},
        Page::Storage=>{p.rect_stroke(egui::Rect::from_center_size(center,Vec2::new(16.,14.)),3,s,egui::StrokeKind::Inside);line((-7.,0.),(7.,0.));line((-4.,4.),(0.,4.));},
        Page::Settings=>{p.circle_stroke(center,6.,s);p.circle_stroke(center,2.,s);for i in 0..8{let a=i as f32*std::f32::consts::TAU/8.;let v=Vec2::new(a.cos(),a.sin());p.line_segment([center+v*6.,center+v*9.],s);}}
    };
    p.text(Pos2::new(rect.left()+37.,rect.center().y),egui::Align2::LEFT_CENTER,page.title(),egui::FontId::proportional(15.),if selected{Color32::WHITE}else{MUTED});
    response
}

pub fn stat(ui:&mut egui::Ui,value:&str,label:&str){
    egui::Frame::new().fill(RAISED).corner_radius(9).inner_margin(12).show(ui,|ui|{
        ui.set_min_width(ui.available_width());
        ui.label(egui::RichText::new(value).size(19.0).strong());
        ui.label(egui::RichText::new(label).small().color(MUTED));
    });
}
