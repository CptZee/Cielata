use super::*;
use serde_json::json;
#[derive(Default)]
pub struct Community {
    handle: String,
    peer: String,
    body: String,
    collection: String,
    share_filter: String,
    public: bool,
    discover: bool,
    data: Value,
    job: Option<Job>,
    pending: String,
    error: String,
    next: f64,
    view: String,
}
impl Community {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        lib: &library::Library,
        invite: Option<String>,
    ) -> Option<Value> {
        if !lib.signed_in() {
            return None;
        }
        let mut pick = None;
        title::section(ui, "Friends, messages and shared collections", |ui| {
            let now = ui.input(|i| i.time);
            if let Some(result) = self.job.as_mut().and_then(Job::poll).cloned() {
                self.job = None;
                self.next = now + 12.;
                match result {
                    Ok(data) => {
                        self.data = data;
                        self.error.clear();
                        if self.pending == "send" {
                            self.body.clear();
                        }
                    }
                    Err(e) => self.error = e,
                }
            }
            let mut action = "";
            let mut extra = json!({});
            if self.job.is_some() {
                crate::skeleton::inline(ui);
            }
            if !self.error.is_empty() {
                ui.label(&self.error);
            }
            ui.add_enabled_ui(self.job.is_none(),|ui|{
 if self.data.is_null(){if ui.button("Load community").clicked(){action="list";}return}
 if self.data["handle"].is_null(){
 ui.label("Choose a public handle. Use 3–24 letters, numbers or underscores. This cannot be changed.");
 ui.horizontal_wrapped(|ui|{ui.add(profiles::field_input(&mut self.handle).hint_text("Public handle"));if ui.button("Register handle").clicked(){action="register";}});
 return;
 }
 ui.strong(format!("@{}",field(&self.data,"handle")));
 ui.horizontal_wrapped(|ui|{
 ui.add(profiles::field_input(&mut self.peer).hint_text("Find by handle").char_limit(24));
 if ui.button("View").clicked(){self.view=self.peer.trim().to_lowercase();self.discover=false;action="list";}
 if ui.button("My collections").clicked(){self.view.clear();self.discover=false;action="list";}
 if ui.button("Community picks").clicked(){self.view.clear();self.discover=true;action="list";}
 });
 let mut following=false;
 ui.horizontal_wrapped(|ui|{
 for person in self.data["people"].as_array().into_iter().flatten(){
 let handle=field(person,"handle");
 if handle==self.view{following=person["following"]==true;}
 let relation=if person["following"]==true&&person["follower"]==true{"Friend"}else if person["following"]==true{"Following"}else{"Follower"};
 let status=field(person,"activity");
 let caption=if relation=="Friend"&&!status.is_empty(){format!("@{handle}  ·  {status}")}else{format!("{handle} · {relation}")};
 if ui.button(caption).clicked(){self.view=handle.into();self.discover=false;action="list";}
 }
 });
 if !self.view.is_empty(){
 ui.horizontal_wrapped(|ui|{
 ui.strong(format!("@{}",self.view));
 if ui.button(if following{"Unfollow"}else{"Follow"}).clicked(){action=if following{"unfollow"}else{"follow"};}
 });
 if self.data["friend"]==true{
 ui.weak("Private messages are stored on the server. Only mutual followers can exchange messages.");
 ScrollArea::vertical().id_salt(("messages",&self.view)).max_height(180.).stick_to_bottom(true).follow(ui,|ui|{
 for msg in self.data["messages"].as_array().into_iter().flatten(){
 let who=if msg["mine"]==true{"You"}else{&self.view};
 ui.label(format!("{who}   {}",field(msg,"body")));
 }
 });
 ui.horizontal_wrapped(|ui|{
 ui.add(profiles::field_input(&mut self.body).hint_text("Message").char_limit(300));
 if ui.button("Send").clicked()&&!self.body.trim().is_empty(){action="send";extra["body"]=json!(self.body);}
 if let Some(invite)=invite&&ui.button("Insert party invite").clicked(){self.body=invite;}
 });
 }else{ui.weak("Follow each other to unlock messages and friends-only collections.");}
 }else if !self.discover{
 ui.separator();
 ui.strong("My collections");
 ui.horizontal_wrapped(|ui|{
 ui.add(profiles::field_input(&mut self.collection).hint_text("Collection name").char_limit(48));
 crate::player::panel::switch(ui,"Public to signed-in members",&mut self.public);
 });
 if lib.saved.is_empty(){
 ui.weak("Save a title in your library to share it here.");
 } else {
 ui.label("Share a saved title");
 if lib.saved.len()>4 || !self.share_filter.is_empty(){
 ui.add(profiles::field_input(&mut self.share_filter).hint_text("Search saved titles"));
 }
 let query=self.share_filter.trim().to_lowercase();
 egui::ScrollArea::vertical().id_salt("share_titles").max_height(190.).auto_shrink([false,true]).follow(ui,|ui|{
 let mut found=false;
 for m in lib.titles.iter().filter(|m|lib.saved.contains(field(m,"id")) && field(m,"name").to_lowercase().contains(&query)){
 found=true;
 ui.horizontal_wrapped(|ui|{
 if ui.button("Share").clicked(){
 action="share";extra=json!({"media":m["id"],"kind":m["type"],"title":m["name"],"collection":self.collection,"public":self.public});
 }
 ui.label(field(m,"name"));
 ui.weak(field(m,"type"));
 });
 }
 if !found {ui.weak("No matching saved titles.");}
 });
 }
 }
 ui.separator();
 for v in self.data["picks"].as_array().into_iter().flatten(){
 ui.horizontal_wrapped(|ui|{
 ui.weak(format!("@{} · {} · {}",field(v,"handle"),field(v,"collection"),if v["public"]==true{"Public"}else{"Friends"}));
 if ui.link(field(v,"name")).clicked(){pick=Some(v.clone());}
 if ui.selectable_label(v["voted"]==true,format!("Vote · {}",v["votes"])).clicked(){action="vote";extra=json!({"voted":v["voted"]!=true,"media":v["id"],"handle":v["handle"]});}
 if v["mine"]==true&&ui.button("Unshare").clicked(){action="remove";extra["media"]=v["id"].clone();}
 });
 }
 if ui.button("Refresh").clicked(){action="list";}
 });
            if self.job.is_none() && (action != "" || now >= self.next) {
                if action == "" {
                    action = "list";
                }
                self.pending = action.into();
                extra["action"] = json!(action);
                if extra["handle"].is_null() {
                    extra["handle"] = json!(if action == "register" {
                        &self.handle
                    } else {
                        &self.view
                    });
                }
                extra["discover"] = json!(self.discover);
                self.job = Some(lib.community(ui.ctx(), extra));
            }
            ui.ctx().request_repaint_after(Duration::from_secs(12));
        });
        pick
    }
}

use crate::television::FollowFocus;
