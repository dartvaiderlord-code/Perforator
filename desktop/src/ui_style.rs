use eframe::egui::{self,Color32,Stroke,Vec2,Pos2};
use perforator_core::SpeedMode;
pub const BG:Color32=Color32::from_rgb(18,19,21);
pub const CARD:Color32=Color32::from_rgb(27,29,32);
pub const RAISED:Color32=Color32::from_rgb(35,39,43);
pub const BORDER:Color32=Color32::from_rgb(53,57,62);
pub const ACCENT:Color32=Color32::from_rgb(255,174,77);
pub const MUTED:Color32=Color32::from_rgb(159,168,178);
pub const GREEN:Color32=Color32::from_rgb(112,205,166);
static LIGHT:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
fn light()->bool{LIGHT.load(std::sync::atomic::Ordering::Relaxed)}
pub fn bg()->Color32{if light(){Color32::from_rgb(243,244,246)}else{BG}}
pub fn card_color()->Color32{if light(){Color32::WHITE}else{CARD}}
pub fn raised()->Color32{if light(){Color32::from_rgb(233,236,240)}else{RAISED}}
pub fn border()->Color32{if light(){Color32::from_rgb(210,214,220)}else{BORDER}}
pub fn muted()->Color32{if light(){Color32::from_rgb(82,91,102)}else{MUTED}}
pub fn text_color()->Color32{if light(){Color32::from_rgb(27,30,35)}else{Color32::from_rgb(235,237,240)}}
fn theme_path()->Option<std::path::PathBuf>{dirs::data_local_dir().map(|p|p.join("Perforator").join("theme.txt"))}
pub fn load_theme()->bool{theme_path().and_then(|p|std::fs::read_to_string(p).ok()).is_some_and(|v|v.trim()=="light")}
pub fn save_theme(value:bool){if let Some(path)=theme_path(){if let Some(dir)=path.parent(){let _=std::fs::create_dir_all(dir);}let _=std::fs::write(path,if value{"light"}else{"dark"});}}

#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Page{Transfer,Contacts,Storage,Settings}
impl Page{
    pub const ALL:[Self;4]=[Self::Transfer,Self::Contacts,Self::Storage,Self::Settings];
    pub fn title(self)->&'static str{match self{Self::Transfer=>"Передача",Self::Contacts=>"Контакты",Self::Storage=>"Хранилище",Self::Settings=>"Настройки"}}
}
pub fn mode_name(mode:SpeedMode)->&'static str{match mode{SpeedMode::Stable=>"Стабильный",SpeedMode::Auto=>"Автоматический",SpeedMode::Fast=>"Максимальная скорость"}}
pub fn install(ctx:&egui::Context,value:bool){
    LIGHT.store(value,std::sync::atomic::Ordering::Relaxed);
    let theme=if value{egui::Theme::Light}else{egui::Theme::Dark};
    ctx.set_theme(theme);
    let mut style=egui::Style::default();
    let mut v=if value{egui::Visuals::light()}else{egui::Visuals::dark()};
    v.panel_fill=bg();v.window_fill=card_color();v.extreme_bg_color=bg();v.faint_bg_color=raised();
    v.override_text_color=Some(text_color());
    v.selection.bg_fill=if value{Color32::from_rgb(255,224,186)}else{Color32::from_rgb(85,60,34)};v.selection.stroke=Stroke::new(1.0,ACCENT);
    v.window_corner_radius=egui::CornerRadius::same(12);
    v.window_stroke=Stroke::new(1.0,border());
    for widget in [&mut v.widgets.inactive,&mut v.widgets.hovered,&mut v.widgets.active,&mut v.widgets.open,&mut v.widgets.noninteractive]{
        widget.corner_radius=egui::CornerRadius::same(8);
        widget.bg_stroke=Stroke::new(1.0,border());
    }
    v.widgets.inactive.bg_fill=raised();v.widgets.inactive.weak_bg_fill=raised();
    v.widgets.hovered.bg_fill=if value{Color32::from_rgb(220,225,232)}else{Color32::from_rgb(47,51,57)};v.widgets.hovered.weak_bg_fill=v.widgets.hovered.bg_fill;
    v.widgets.active.bg_fill=if value{Color32::from_rgb(250,221,185)}else{Color32::from_rgb(66,54,43)};v.widgets.active.weak_bg_fill=v.widgets.active.bg_fill;
    v.widgets.noninteractive.bg_stroke=Stroke::new(1.0,border());
    v.widgets.noninteractive.fg_stroke=Stroke::new(1.0,muted());
    v.widgets.open.bg_fill=raised();v.widgets.open.weak_bg_fill=raised();
    style.visuals=v;
    style.spacing.item_spacing=Vec2::new(9.0,9.0);style.spacing.button_padding=Vec2::new(12.0,7.0);
    style.spacing.interact_size.y=34.0;
    style.text_styles.insert(egui::TextStyle::Body,egui::FontId::proportional(15.0));
    style.text_styles.insert(egui::TextStyle::Button,egui::FontId::proportional(15.0));
    style.text_styles.insert(egui::TextStyle::Small,egui::FontId::proportional(13.0));
    style.text_styles.insert(egui::TextStyle::Heading,egui::FontId::proportional(25.0));
    style.spacing.window_margin=egui::Margin::same(18);
    style.spacing.menu_margin=egui::Margin::same(8);
    ctx.set_style_of(theme,style);
    ctx.request_repaint();
}
pub fn card<R>(ui:&mut egui::Ui,add:impl FnOnce(&mut egui::Ui)->R)->R{
    egui::Frame::new().fill(card_color()).stroke(Stroke::new(1.0,border())).corner_radius(12).inner_margin(18).show(ui,|ui|{ui.set_min_width(ui.available_width());add(ui)}).inner
}
pub fn primary(ui:&mut egui::Ui,text:&str)->egui::Response{
    ui.add(egui::Button::new(egui::RichText::new(text).size(15.0).strong().color(Color32::from_rgb(24,19,14))).fill(ACCENT).stroke(Stroke::NONE).min_size(Vec2::new(112.0,42.0)))
}
pub fn nav(ui:&mut egui::Ui,page:Page,selected:bool)->egui::Response{
    let (rect,response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),43.0),egui::Sense::click());
    if selected{ui.painter().rect_filled(rect,8,raised());}else if response.hovered(){ui.painter().rect_filled(rect,8,if light(){Color32::from_rgb(238,240,243)}else{Color32::from_rgb(31,34,37)});}
    let c=if selected{ACCENT}else{muted()};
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
    p.text(Pos2::new(rect.left()+37.,rect.center().y),egui::Align2::LEFT_CENTER,page.title(),egui::FontId::proportional(15.),if selected{text_color()}else{muted()});
    response
}

pub fn stat(ui:&mut egui::Ui,value:&str,label:&str){
    egui::Frame::new().fill(raised()).corner_radius(9).inner_margin(12).show(ui,|ui|{
        ui.set_min_width(ui.available_width());
        ui.label(egui::RichText::new(value).size(19.0).strong());
        ui.label(egui::RichText::new(label).small().color(muted()));
    });
}

// Native clipboard via the existing arboard dependency; cursor indices are Unicode scalar offsets.
fn byte_at(s:&str,index:usize)->usize{s.char_indices().nth(index).map(|(n,_)|n).unwrap_or(s.len())}
pub fn edit(ui:&mut egui::Ui,text:&mut String,multiline:bool,hint:&str,width:f32){
    use egui::text::{CCursor,CCursorRange};
    let width=if width<=0.0{ui.available_width()}else{width};
    let mut output=if multiline{egui::TextEdit::multiline(text).desired_rows(3).desired_width(width).hint_text(hint).show(ui)}
        else{egui::TextEdit::singleline(text).desired_width(width).hint_text(hint).show(ui)};
    let count=text.chars().count();
    let (lo,hi)=output.cursor_range.map(|r|{
        let a=r.primary.ccursor.index.min(count);let b=r.secondary.ccursor.index.min(count);(a.min(b),a.max(b))
    }).unwrap_or((count,count));
    let mut cursor=None;
    output.response.context_menu(|ui|{
        if ui.add_enabled(lo!=hi,egui::Button::new("Вырезать       Ctrl+X")).clicked(){
            let a=byte_at(text,lo);let b=byte_at(text,hi);
            ui.ctx().copy_text(text[a..b].to_owned());text.replace_range(a..b,"");
            cursor=Some((lo,lo));ui.close_menu();
        }
        if ui.add_enabled(lo!=hi,egui::Button::new("Копировать    Ctrl+C")).clicked(){
            ui.ctx().copy_text(text[byte_at(text,lo)..byte_at(text,hi)].to_owned());ui.close_menu();
        }
        if ui.button("Вставить         Ctrl+V").clicked(){
            if let Ok(mut clipboard)=arboard::Clipboard::new(){if let Ok(value)=clipboard.get_text(){
                let value=if multiline{value}else{value.replace(['\r','\n']," ")};
                if value.len()<=1024*1024{
                    let a=byte_at(text,lo);let b=byte_at(text,hi);
                    text.replace_range(a..b,&value);let end=lo+value.chars().count();cursor=Some((end,end));
                }
            }}ui.close_menu();
        }
        ui.separator();
        if ui.button("Выделить всё    Ctrl+A").clicked(){cursor=Some((0,text.chars().count()));ui.close_menu();}
    });
    if let Some((a,b))=cursor{
        output.state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a),CCursor::new(b))));
        output.state.store(ui.ctx(),output.response.id);output.response.request_focus();
    }
}
fn settings_path()->Option<std::path::PathBuf>{dirs::data_local_dir().map(|p|p.join("Perforator").join("speed.json"))}
pub fn load_settings()->Option<perforator_core::SpeedSettings>{
    let s=std::fs::read_to_string(settings_path()?).ok()?;let v:perforator_core::SpeedSettings=serde_json::from_str(&s).ok()?;v.validate().ok()?;Some(v)
}
pub fn save_settings(v:perforator_core::SpeedSettings){
    if let Some(path)=settings_path(){if let Some(dir)=path.parent(){let _=std::fs::create_dir_all(dir);}
        if let Ok(s)=serde_json::to_string(&v){let _=std::fs::write(path,s);}
    }
}
#[cfg(test)] mod tests{
    use super::*;
    #[test]fn unicode_selection(){assert_eq!(byte_at("а😀z",2),6);assert_eq!(byte_at("а😀z",99),7);}
}

pub fn action(ui:&mut egui::Ui,label:&str,min_width:f32)->egui::Response{
    ui.add(egui::Button::new(egui::RichText::new(label).size(14.0)).fill(card_color())
        .stroke(Stroke::new(1.0,border())).min_size(Vec2::new(min_width,40.0)))
}
pub fn heading(ui:&mut egui::Ui,label:&str){
    ui.label(egui::RichText::new(label).size(26.0).strong().color(text_color()));
}
pub fn secondary(ui:&mut egui::Ui,label:&str){
    ui.label(egui::RichText::new(label).size(13.0).color(muted()));
}
pub fn direction(ui:&mut egui::Ui,label:&str,selected:bool,width:f32)->egui::Response{
    ui.add_sized([width.max(80.0),44.0],egui::Button::new(egui::RichText::new(label).size(15.0).strong()
        .color(if selected{Color32::from_rgb(24,19,14)}else{text_color()}))
        .fill(if selected{ACCENT}else{raised()}).stroke(Stroke::new(1.0,if selected{ACCENT}else{border()})))
}
pub fn speed_row(ui:&mut egui::Ui,mode:SpeedMode,selected:bool)->egui::Response{
    let (rect,response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),54.0),egui::Sense::click());
    let p=ui.painter();
    p.rect_filled(rect,10,if response.hovered(){raised()}else{card_color()});
    p.rect_stroke(rect,10,Stroke::new(1.0,if selected{ACCENT}else{border()}),egui::StrokeKind::Inside);
    let center=Pos2::new(rect.left()+20.0,rect.center().y);
    let s=Stroke::new(1.6,ACCENT);
    let at=|x:f32,y:f32|center+Vec2::new(x,y);
    let pts=match mode{
        SpeedMode::Stable=>vec![at(0.,-9.),at(8.,-5.),at(7.,3.),at(0.,9.),at(-7.,3.),at(-8.,-5.),at(0.,-9.)],
        SpeedMode::Auto=>vec![at(-8.,5.),at(-2.,-1.),at(2.,3.),at(9.,-6.),at(3.,-6.),at(9.,-6.),at(9.,0.)],
        SpeedMode::Fast=>vec![at(2.,-10.),at(-7.,1.),at(-1.,1.),at(-3.,10.),at(8.,-3.),at(2.,-3.),at(2.,-10.)],
    };
    p.add(egui::Shape::line(pts,s));
    p.text(Pos2::new(rect.left()+40.,rect.center().y),egui::Align2::LEFT_CENTER,mode_name(mode),egui::FontId::proportional(15.),text_color());
    let radio=Pos2::new(rect.right()-19.,rect.center().y);
    p.circle_stroke(radio,6.0,Stroke::new(1.5,if selected{ACCENT}else{muted()}));
    if selected{p.circle_filled(radio,3.0,ACCENT);}
    response
}
#[cfg(test)]
mod theme_tests{
    use super::*;
    #[test] fn chosen_theme_survives_opposite_system_theme(){
        let ctx=egui::Context::default();
        for light in [false,true,false]{
            install(&ctx,light);
            let system=if light{egui::Theme::Dark}else{egui::Theme::Light};
            let _=ctx.run(egui::RawInput{system_theme:Some(system),..Default::default()},|ctx|{
                assert_eq!(ctx.theme(),if light{egui::Theme::Light}else{egui::Theme::Dark});
                assert_eq!(ctx.style().visuals.panel_fill,bg());
                assert_eq!(ctx.style().visuals.override_text_color,Some(text_color()));
                assert_eq!(ctx.style().spacing.interact_size.y,34.0);
            });
        }
    }
}

// A single measured hit target: unlike a nested right-to-left layout, the
// label, indicator and chevron have explicit, non-overlapping positions.
const MODE_PILL_HEIGHT:f32=32.0;
const MODE_PILL_CHROME:f32=55.0;
pub fn mode_picker(ui:&mut egui::Ui,current:SpeedMode,enabled:bool)->Option<SpeedMode>{
    let font=egui::FontId::proportional(14.0);
    let color=if enabled{text_color()}else{muted()};
    let galley=ui.painter().layout_no_wrap(mode_name(current).to_owned(),font,color);
    let (rect,response)=ui.allocate_exact_size(Vec2::new(galley.size().x.ceil()+MODE_PILL_CHROME,MODE_PILL_HEIGHT),egui::Sense::click());
    let p=ui.painter();
    p.rect_filled(rect,12,if enabled&&response.hovered(){raised()}else{card_color()});
    p.rect_stroke(rect,12,Stroke::new(1.0,border()),egui::StrokeKind::Inside);
    p.circle_filled(Pos2::new(rect.left()+13.0,rect.center().y),3.5,if enabled{GREEN}else{muted()});
    let y=rect.center().y-galley.size().y/2.0;
    p.galley(Pos2::new(rect.left()+25.0,y),galley,color);
    let c=Pos2::new(rect.right()-13.0,rect.center().y);
    p.add(egui::Shape::line(vec![c+Vec2::new(-4.0,-2.0),c+Vec2::new(0.0,2.0),c+Vec2::new(4.0,-2.0)],Stroke::new(1.4,muted())));
    let id=ui.make_persistent_id("header_mode_picker");
    if !enabled{
        if ui.memory(|m|m.is_popup_open(id)){ui.memory_mut(|m|m.close_popup());}
        response.on_hover_text("Режим можно изменить перед следующей передачей");
        return None;
    }
    if response.clicked(){ui.memory_mut(|m|m.toggle_popup(id));}
    let mut choice=None;
    egui::popup::popup_below_widget(ui,id,&response,egui::popup::PopupCloseBehavior::CloseOnClickOutside,|ui|{
        ui.set_min_width(236.0);
        ui.vertical(|ui|{
            for mode in [SpeedMode::Stable,SpeedMode::Auto,SpeedMode::Fast]{
                if speed_row(ui,mode,mode==current).clicked(){choice=Some(mode);ui.memory_mut(|m|m.close_popup());}
            }
        });
    });
    choice
}
#[cfg(test)]
mod mode_picker_tests{
    use super::*;
    #[test]fn pill_reserves_space_for_all_labels(){
        let ctx=egui::Context::default();
        let _=ctx.run(egui::RawInput::default(),|ctx|{
            egui::CentralPanel::default().show(ctx,|ui|{
                for mode in [SpeedMode::Stable,SpeedMode::Auto,SpeedMode::Fast]{
                    let label=ui.painter().layout_no_wrap(mode_name(mode).to_owned(),egui::FontId::proportional(14.0),text_color());
                    let width=label.size().x.ceil()+MODE_PILL_CHROME;
                    assert!(25.0+label.size().x+8.0<=width-17.0);
                    assert!(label.size().y+8.0<=MODE_PILL_HEIGHT);
                    assert!(mode_picker(ui,mode,true).is_none());
                }
            });
        });
    }
}
