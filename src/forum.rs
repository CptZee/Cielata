use crate::{
    Job, Value, controls, discovery, field, library::Library, posters::Posters, search,
    social::Social,
};
use eframe::egui::{self, *};

#[derive(Default, Clone, Copy, PartialEq, Debug, Hash)]
pub enum Page {
    #[default]
    Closed,
    News,
    Forum,
}
#[derive(Default)]
pub struct Hub {
    pub page: Page,
    pub returning: Page,
    pub news: crate::news::News,
    pub forum: Forum,
}
#[derive(Default)]
pub struct Forum {
    feed: Discussions,
    browse: bool,
    pub board: Option<Value>,
    query: String,
    results: Vec<search::Group>,
    catalog: Option<Job>,
    filter: usize,
    pub from_news: bool,
}
pub enum Action {
    Title(Value),
    SignIn,
}
impl Forum {
    pub fn reset_catalog(&mut self) {
        self.catalog = None;
        self.results.clear();
    }
    pub fn clear_private_posts(&mut self) {
        self.feed = Default::default();
    }
    pub fn search(&mut self, ctx: &Context, term: String) {
        self.board = None;
        self.query = term;
        self.results = if self.query.trim().is_empty() {
            vec![]
        } else {
            search::groups(ctx, self.query.trim())
        };
        self.filter = 0;
    }
    pub fn page(
        &mut self,
        ui: &mut Ui,
        lib: &mut Library,
        art: &mut Posters,
        social: &mut Social,
        locale: &str,
    ) -> Option<Action> {
        let mut action = None;
        if let Some(m) = self.board.clone() {
            if ui
                .add(controls::action("Back"))
                .on_hover_text("All boards")
                .clicked()
            {
                crate::navigation::back(ui.ctx());
                self.board = None;
                return None;
            }
            let id = field(&m, "id");
            let followed = lib.boards.iter().any(|v| v["id"] == id);
            panel(ui, |ui| {
                ui.horizontal_top(|ui|{
                let (r,_)=ui.allocate_exact_size(vec2(84.,126.),Sense::hover());
                art.paint(ui,field(&m,"poster"),r);
                ui.vertical(|ui|{
                    ui.colored_label(ui.visuals().hyperlink_color,if m["type"]=="series"{"SERIES   /   FORUM"}else{"MOVIES   /   FORUM"});
                    ui.heading(field(&m,"name"));
                    ui.horizontal_wrapped(|ui|{
                        if ui.add(controls::action(if followed{"Following"}else{"Follow board"})).clicked(){
                            if followed{lib.boards.retain(|v|v["id"]!=id)}else{lib.boards.insert(0,serde_json::json!({"id":id,"name":m["name"],"type":m["type"],"poster":m["poster"],"releaseInfo":m["releaseInfo"]}));}
                        }
                        if ui.add(controls::action("View title")).clicked(){action=Some(Action::Title(m.clone()));}
                    });
                });
            });
            });
            if !lib.signed_in() && ui.link("Open Profile to sign in").clicked() {
                action = Some(Action::SignIn)
            }
            self.feed.refresh();
            social.title(ui, lib, id, false);
            return action;
        }
        ui.horizontal_wrapped(|ui| {
            ui.heading("Forum");
            if ui
                .add(
                    Button::new("+  Create post")
                        .corner_radius(18.)
                        .fill(ui.visuals().selection.bg_fill),
                )
                .clicked()
            {
                if !lib.signed_in() {
                    action = Some(Action::SignIn);
                } else {
                    self.browse = true;
                    self.filter = 0;
                    self.query.clear();
                    self.results.clear();
                }
            }
            if lib.signed_in() {
                ui.selectable_value(&mut self.browse, false, "Posts");
                ui.selectable_value(&mut self.browse, true, "Boards");
            }
        });
        if self.browse {
            ui.weak("Choose a board to write a post or review.");
        } else if !lib.signed_in() {
            ui.weak("Browse title boards or sign in to read and join discussions.");
        }
        if action.is_some() {
            return action;
        }
        let mut submit = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                TextEdit::singleline(&mut self.query)
                    .margin(Margin::symmetric(12, 9))
                    .desired_width((ui.available_width() - 144.).clamp(126., 520.))
                    .hint_text("Search titles or IMDb ID")
                    .char_limit(100),
            );
            submit = ui.add(controls::action("Search")).clicked()
                || r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        });
        if submit {
            self.search(ui.ctx(), self.query.clone());
        }
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["Discover", "Following", "My library", "Movies", "Series"]
                .iter()
                .enumerate()
            {
                if controls::tab(ui, label, self.filter == i && self.results.is_empty()).clicked() {
                    self.filter = i;
                    self.feed = Discussions {
                        account: self.feed.account,
                        hidden: std::mem::take(&mut self.feed.hidden),
                        ..Default::default()
                    };
                    self.results.clear();
                    self.query.clear();
                }
            }
        });
        ui.add_space(6.);
        if !self.results.is_empty() {
            for group in &mut self.results {
                if let Some(m) = ui
                    .push_id(group.kind, |ui| group.show(ui, art, locale))
                    .inner
                {
                    self.board = Some(m);
                }
            }
            return None;
        }
        let rows = match self.filter {
            1 => lib.boards.as_slice(),
            2 => lib.titles.as_slice(),
            _ if !crate::cinemeta(ui.ctx()) => lib.titles.as_slice(),
            _ => {
                let job = self
                    .catalog
                    .get_or_insert_with(|| Job::run(ui.ctx(), || discovery::mixed_home("top")));
                match job.poll() {
                    None => {
                        crate::skeleton::forum(ui, true);
                        return None;
                    }
                    Some(Err(_)) => {
                        ui.label("Could not load boards.");
                        if ui.button("Retry").clicked() {
                            self.catalog = None;
                        }
                        return None;
                    }
                    Some(Ok(data)) => data["metas"]
                        .as_array()
                        .map(Vec::as_slice)
                        .unwrap_or_default(),
                }
            }
        };
        let items = rows
            .iter()
            .filter(|m| match self.filter {
                3 => m["type"] == "movie",
                4 => m["type"] == "series",
                _ => true,
            })
            .take(60)
            .collect::<Vec<_>>();
        if items.is_empty() {
            ui.weak(if self.filter == 1 {
                "Follow a board to keep it here."
            } else {
                "Save or watch a title to find its board here."
            });
        }
        if !lib.signed_in() || self.feed.account != lib.account_key() {
            self.feed = Discussions {
                account: lib.account_key(),
                ..Default::default()
            };
        }
        if !items.is_empty() && lib.signed_in() && !self.browse {
            let wide = ui.available_width() > 820.;
            let w = ui.available_width();
            let mut pick = None;
            let mut sidebar = |ui: &mut Ui, art: &mut Posters| {
                panel(ui, |ui| {
                    ui.label(RichText::new("Explore boards").strong().size(18.));
                    for &m in items.iter().take(if wide { 8 } else { 3 }) {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(32., 44.), Sense::hover());
                            art.paint(ui, field(m, "poster"), r);
                            if ui.link(field(m, "name")).clicked() {
                                pick = Some(m.clone());
                            }
                        });
                    }
                    if ui.link("See all boards  ›").clicked() {
                        self.browse = true;
                    }
                });
            };
            if wide {
                let selection = ui
                    .horizontal_top(|ui| {
                        let feed_pick = ui
                            .allocate_ui_with_layout(
                                vec2(w - 280., 0.),
                                Layout::top_down(Align::Min),
                                |ui| self.feed.show(ui, lib, &items, art),
                            )
                            .inner;
                        ui.allocate_ui_with_layout(
                            vec2(260., 0.),
                            Layout::top_down(Align::Min),
                            |ui| sidebar(ui, art),
                        );
                        feed_pick
                    })
                    .inner;
                pick = pick.or(selection);
            } else {
                let selection = self.feed.show(ui, lib, &items, art);
                sidebar(ui, art);
                pick = pick.or(selection);
            }
            self.board = pick;
            return None;
        }
        let columns = (ui.available_width() / 365.).floor().clamp(1., 3.) as usize;
        let mut pick = None;
        for group in items.chunks(columns) {
            ui.columns(columns, |cols| {
                for (ui, m) in cols.iter_mut().zip(group) {
                    let (r, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 110.), Sense::click());
                    if ui.is_rect_visible(r) {
                        let accent = ui.visuals().hyperlink_color;
                        let active = response.hovered() || response.has_focus();
                        ui.painter().rect_filled(
                            r,
                            12.,
                            ui.visuals()
                                .window_fill
                                .lerp_to_gamma(accent, if active { 0.14 } else { 0. }),
                        );
                        art.paint(
                            ui,
                            field(m, "poster"),
                            Rect::from_min_size(r.min + vec2(11., 11.), vec2(59., 88.)),
                        );
                        let p = ui
                            .painter()
                            .with_clip_rect(r.shrink(10.).intersect(ui.clip_rect()));
                        let pos = r.min + vec2(84., 15.);
                        let kind = if m["type"] == "series" {
                            "Series"
                        } else {
                            "Movie"
                        };
                        p.text(
                            pos,
                            Align2::LEFT_TOP,
                            format!("{kind}   ·   {}", field(m, "releaseInfo")),
                            FontId::proportional(13.),
                            accent,
                        );
                        let mut job = egui::text::LayoutJob::simple(
                            field(m, "name").into(),
                            FontId::proportional(17.),
                            ui.visuals().text_color(),
                            r.width() - 102.,
                        );
                        job.wrap.max_rows = 2;
                        p.galley(pos + vec2(0., 21.), p.layout_job(job), Color32::WHITE);
                        p.text(
                            pos + vec2(0., 65.),
                            Align2::LEFT_TOP,
                            if lib.boards.iter().any(|v| v["id"] == m["id"]) {
                                "Following   ·   Open board  ›"
                            } else {
                                "Open discussion  ›"
                            },
                            FontId::proportional(14.),
                            accent,
                        );
                    }
                    response.widget_info(|| {
                        WidgetInfo::labeled(WidgetType::Button, true, field(m, "name"))
                    });
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        pick = Some((*m).clone());
                    }
                }
            });
        }
        self.board = pick;
        action
    }
}
fn panel(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    crate::presentation::surface(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        f(ui);
    });
}
impl crate::App {
    pub fn hub_page(&mut self, ctx: &Context) {
        use crate::television::FollowFocus;
        let page = self.hub.page;
        let detail = self
            .hub
            .forum
            .board
            .as_ref()
            .map(|m| field(m, "id"))
            .or_else(|| self.hub.news.story.as_ref().map(|m| field(m, "url")))
            .unwrap_or("");
        let key = Id::new(("hub", page, detail, self.house.index()));
        let mut action = None;
        let mut back = !self.menu_open
            && !crate::presentation::modal(ctx)
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        CentralPanel::default()
            .frame(
                Frame::central_panel(&ctx.style()).inner_margin(Margin::symmetric(
                    crate::presentation::gutter(ctx.screen_rect().width()),
                    14,
                )),
            )
            .show(ctx, |ui| {
                crate::presentation::page(ui, key);
                crate::navigation::page_scroll(ui, key)
                    .auto_shrink([false, false])
                    .follow(ui, |ui| match page {
                        Page::News => {
                            if let Some(term) =
                                self.hub.news.page(ui, &mut self.posters, &mut self.watch)
                            {
                                self.hub.page = Page::Forum;
                                self.hub.forum.from_news = true;
                                self.hub.forum.search(ctx, term);
                            }
                        }
                        Page::Forum => {
                            if self.hub.forum.from_news
                                && self.hub.forum.board.is_none()
                                && ui.link("‹  Back to article").clicked()
                            {
                                back = true;
                            }
                            action = self.hub.forum.page(
                                ui,
                                &mut self.watch,
                                &mut self.posters,
                                &mut self.social,
                                &self.house.user().locale,
                            );
                        }
                        Page::Closed => {}
                    });
            });
        if back {
            crate::navigation::back(ctx);
            match page {
                Page::Forum if self.hub.forum.board.take().is_some() => {}
                Page::Forum if self.hub.forum.from_news => {
                    self.hub.page = Page::News;
                    self.hub.forum.from_news = false;
                }
                Page::News if self.hub.news.story.take().is_some() => {}
                _ => self.hub.page = Page::Closed,
            }
        }
        match action {
            Some(Action::Title(m)) => {
                self.open_release(ctx, m, String::new());
                self.hub.returning = page;
            }
            Some(Action::SignIn) => {
                self.close_pages();
                self.selected = None;
                self.settings = false;
                self.profile_page = true;
                self.profile_tab = "Account";
            }
            None => {}
        }
    }
}

#[derive(Default)]
struct Discussions {
    account: Option<u64>,
    keyword: String,
    unanswered: bool,
    liked_only: bool,
    scope: Scope,
    hidden: std::collections::HashSet<(String, String)>,
    boards: Vec<BoardPosts>,
    sort: usize,
    limit: usize,
    thread: Option<(String, String)>,
}
struct BoardPosts {
    id: String,
    job: Option<Job>,
    posts: Vec<Value>,
    loaded: bool,
    error: bool,
}
impl BoardPosts {
    fn request(&mut self, ctx: &Context, lib: &Library, action: &str, id: &str) {
        self.job=Some(lib.discussion(ctx,serde_json::json!({"media":self.id,"channel":"comments","action":action,"id":id,"seconds":0})));
    }
}
fn rank(p: &Value, sort: usize, replies: usize) -> (u64, &str) {
    let likes = p["likes"].as_u64().unwrap_or(0);
    (
        match sort {
            0 => likes + replies as u64,
            1 => 0,
            _ => likes,
        },
        field(p, "created"),
    )
}
impl Discussions {
    fn refresh(&mut self) {
        for b in &mut self.boards {
            if b.job.is_none() {
                b.loaded = false;
                b.error = false;
            }
        }
    }
    fn reconcile(&mut self, current: &[&Value]) {
        if self
            .boards
            .iter()
            .map(|b| b.id.as_str())
            .eq(current.iter().map(|m| field(m, "id")))
        {
            return;
        }
        let mut old: std::collections::HashMap<_, _> =
            self.boards.drain(..).map(|b| (b.id.clone(), b)).collect();
        self.boards = current
            .iter()
            .map(|m| {
                let id = field(m, "id");
                old.remove(id).unwrap_or_else(|| BoardPosts {
                    id: id.into(),
                    job: None,
                    posts: vec![],
                    loaded: false,
                    error: false,
                })
            })
            .collect();
        if self
            .thread
            .as_ref()
            .is_some_and(|(id, _)| !self.boards.iter().any(|b| &b.id == id))
        {
            self.thread = None;
        }
    }
    fn show(
        &mut self,
        ui: &mut Ui,
        lib: &Library,
        items: &[&Value],
        art: &mut Posters,
    ) -> Option<Value> {
        let mut pick = None;
        let limit = self.limit.max(5).min(items.len());
        let current = &items[..limit];
        self.reconcile(current);
        ui.horizontal_wrapped(|ui| {
            for (scope, label) in [
                (Scope::All, "All threads"),
                (Scope::Mine, "My posts"),
                (Scope::Replied, "My replies"),
                (Scope::Hidden, "Hidden"),
            ] {
                if ui
                    .add(
                        Button::new(label)
                            .selected(self.scope == scope)
                            .corner_radius(18.),
                    )
                    .clicked()
                {
                    self.scope = scope;
                    self.thread = None;
                }
            }
        });
        if self.scope == Scope::Hidden {
            ui.horizontal_wrapped(|ui| {
                ui.weak("Hidden only in your feed for this session.");
                if !self.hidden.is_empty() && ui.link("Restore all").clicked() {
                    self.hidden.clear();
                    self.scope = Scope::All;
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["Active", "New", "Top"].iter().enumerate() {
                if ui.selectable_label(self.sort == i, *label).clicked() {
                    self.sort = i;
                }
            }
            if ui.link("Refresh").clicked() {
                self.refresh();
                ui.ctx().request_repaint();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.keyword)
                    .hint_text("Search posts, replies, titles or @handles")
                    .desired_width(285.)
                    .margin(Margin::symmetric(12, 8))
                    .char_limit(100),
            );
            if ui.selectable_label(self.unanswered, "Unanswered").clicked() {
                self.unanswered = !self.unanswered;
            }
            if ui.selectable_label(self.liked_only, "Upvoted").clicked() {
                self.liked_only = !self.liked_only;
            }
            if (!self.keyword.is_empty() || self.unanswered || self.liked_only)
                && ui.link("Clear filters").clicked()
            {
                self.keyword.clear();
                self.unanswered = false;
                self.liked_only = false;
            }
        });
        let keyword = self.keyword.trim().to_lowercase();
        let filtering = self.scope != Scope::All
            || !self.hidden.is_empty()
            || self.unanswered
            || self.liked_only
            || !keyword.is_empty();
        let mut loading = false;
        let mut failed = false;
        let mut roots = vec![];
        let mut running = self.boards.iter().filter(|b| b.job.is_some()).count();
        for (i, b) in self.boards.iter_mut().enumerate() {
            if !b.loaded && b.job.is_none() && !b.error && running < 2 {
                b.request(ui.ctx(), lib, "list", "");
                running += 1;
            }
            if let Some(job) = b.job.as_mut() {
                if let Some(reply) = job.poll() {
                    match reply {
                        Ok(v) => {
                            b.posts = v["posts"].as_array().cloned().unwrap_or_default();
                            b.error = false;
                        }
                        Err(_) => b.error = true,
                    }
                    b.job = None;
                    // The loaded flag prevents polling completed boards on every frame.
                    b.loaded = true;
                    ui.ctx().request_repaint();
                }
            }
            loading |= !b.loaded || b.job.is_some();
            failed |= b.error;
            let counts = reply_index(&b.posts, &keyword);
            for (j, p) in b.posts.iter().enumerate() {
                if crate::social::reply_body(field(p, "body")).0.is_some() {
                    continue;
                }
                let id = field(p, "id");
                let info = counts.get(id).copied().unwrap_or_default();
                if !self.scope.includes(
                    p["mine"] == true,
                    info.mine,
                    self.hidden.contains(&(b.id.clone(), id.to_owned())),
                ) {
                    continue;
                }
                let replies = info.count;
                if self.unanswered && replies != 0 || self.liked_only && p["liked"] != true {
                    continue;
                }
                if !keyword.is_empty()
                    && !info.matched
                    && !matches_post(p, field(p, "body"), &keyword)
                    && !field(items[i], "name").to_lowercase().contains(&keyword)
                {
                    continue;
                }
                roots.push((i, j, replies, info.matched));
            }
        }
        roots.sort_by(|&(i, j, n, _), &(a, b, c, _)| {
            rank(&self.boards[a].posts[b], self.sort, c).cmp(&rank(
                &self.boards[i].posts[j],
                self.sort,
                n,
            ))
        });
        if failed {
            ui.horizontal_wrapped(|ui| {
                ui.weak("Some boards are unavailable. Showing the posts we could load.");
                if ui.button("Retry failed boards").clicked() {
                    for b in &mut self.boards {
                        if b.error {
                            b.loaded = false;
                            b.error = false;
                        }
                    }
                    ui.ctx().request_repaint();
                }
            });
        }
        if loading && !roots.is_empty() {
            ui.weak("Updating discussions…");
        }
        if loading && roots.is_empty() {
            crate::skeleton::forum(ui, false);
        }
        if roots.is_empty() && !loading && !failed {
            panel(ui, |ui| {
                if filtering {
                    ui.strong("No matches in the loaded posts");
                    ui.weak(if self.scope == Scope::Hidden {
                        "No hidden threads match these boards and filters."
                    } else {
                        "Try All threads, clear your filters or load more boards."
                    });
                    return;
                }
                ui.heading("Start a conversation");
                ui.label("No posts in these boards yet. Choose a title to ask a question or share a spoiler-free take.");
            });
        }
        for (i, j, count, matched_reply) in roots {
            let m = items[i];
            let board = &mut self.boards[i];
            let p = &board.posts[j];
            let id = field(p, "id").to_owned();
            let liked = p["liked"] == true;
            let mut vote = false;
            let mut toggle = false;
            let key = (board.id.clone(), id.clone());
            let expanded = self.thread.as_ref() == Some(&key);
            let hidden = self.scope == Scope::Hidden;
            panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(28., 36.), Sense::hover());
                    art.paint(ui, field(m, "poster"), r);
                    if ui.link(RichText::new(field(m, "name")).strong()).clicked() {
                        pick = Some(m.clone());
                    }
                    ui.weak(format!(
                        "@{}   ·   {}",
                        field(p, "handle"),
                        field(p, "created").get(..10).unwrap_or("")
                    ));
                });
                let mut lines = field(p, "body").lines();
                ui.add(
                    Label::new(
                        RichText::new(lines.next().unwrap_or(""))
                            .strong()
                            .size(19.)
                            .line_height(Some(25.)),
                    )
                    .wrap(),
                );
                let rest = lines.collect::<Vec<_>>().join("\n");
                if !rest.is_empty() {
                    ui.add(Label::new(RichText::new(rest).line_height(Some(22.))).wrap());
                }
                ui.horizontal_wrapped(|ui| {
                    let score = p["likes"].as_u64().unwrap_or_default();
                    vote = ui
                        .add_enabled(
                            board.job.is_none() && p["mine"] != true,
                            Button::new(format!("Upvote  ·  {score}"))
                                .selected(liked)
                                .corner_radius(18.),
                        )
                        .on_hover_text(if liked { "Remove upvote" } else { "Upvote" })
                        .clicked();
                    if count > 0
                        && ui
                            .add(
                                Button::new(if expanded {
                                    "Hide replies".to_owned()
                                } else if matched_reply {
                                    "View replies with matches".to_owned()
                                } else {
                                    if count == 1 {
                                        "1 reply".into()
                                    } else {
                                        format!("{count} replies")
                                    }
                                })
                                .corner_radius(18.),
                            )
                            .clicked()
                    {
                        toggle = true;
                    }
                    if ui
                        .add(Button::new("Join discussion").corner_radius(18.))
                        .clicked()
                    {
                        pick = Some(m.clone());
                    }
                    if ui
                        .add(
                            Button::new(if hidden { "Restore" } else { "Hide" }).corner_radius(18.),
                        )
                        .on_hover_text("Only affects your feed for this session")
                        .clicked()
                    {
                        if hidden {
                            self.hidden.remove(&key);
                        } else {
                            self.hidden.insert(key.clone());
                        }
                        self.thread = None;
                    }
                });
                if expanded {
                    for reply in &board.posts {
                        let (parent, text) = crate::social::reply_body(field(reply, "body"));
                        if parent == Some(id.as_str()) {
                            ui.indent(field(reply, "id"), |ui| {
                                let author = format!("@{}", field(reply, "handle"));
                                if matched_reply && matches_post(reply, text, &keyword) {
                                    ui.colored_label(
                                        ui.visuals().hyperlink_color,
                                        format!("{author}   ·   Search match"),
                                    );
                                } else if reply["mine"] == true {
                                    ui.strong(format!("{author}   ·   You"));
                                } else {
                                    ui.weak(author);
                                }
                                ui.add(
                                    Label::new(RichText::new(text).line_height(Some(21.))).wrap(),
                                );
                            });
                        }
                    }
                }
            });
            if vote {
                board.request(ui.ctx(), lib, if liked { "unlike" } else { "like" }, &id);
            }
            if toggle {
                self.thread = if expanded { None } else { Some(key) };
            }
        }
        if items.len() > limit && !loading && ui.button("Load more boards").clicked() {
            self.limit = limit + 5;
        }
        pick
    }
}
#[test]
fn forum_order() {
    let a = serde_json::json!({"created":"2026-01-01","likes":4});
    let b = serde_json::json!({"created":"2026-02-01","likes":1});
    assert!(rank(&a, 0, 0) < rank(&b, 0, 5));
    assert!(rank(&a, 1, 0) < rank(&b, 1, 0));
    assert!(rank(&a, 2, 0) > rank(&b, 2, 5));
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Scope {
    #[default]
    All,
    Mine,
    Replied,
    Hidden,
}
impl Scope {
    fn includes(self, mine: bool, replied: bool, hidden: bool) -> bool {
        if hidden {
            return self == Self::Hidden;
        }
        match self {
            Self::All => true,
            Self::Mine => mine,
            Self::Replied => replied,
            Self::Hidden => false,
        }
    }
}
#[derive(Default, Clone, Copy)]
struct Replies {
    count: usize,
    mine: bool,
    matched: bool,
}
fn matches_post(p: &Value, text: &str, q: &str) -> bool {
    !q.is_empty()
        && (text.to_lowercase().contains(q)
            || format!("@{}", field(p, "handle"))
                .to_lowercase()
                .contains(q))
}
fn reply_index<'a>(posts: &'a [Value], q: &str) -> std::collections::HashMap<&'a str, Replies> {
    let mut counts = std::collections::HashMap::new();
    for p in posts {
        let (parent, text) = crate::social::reply_body(field(p, "body"));
        if let Some(id) = parent {
            let r = counts.entry(id).or_insert_with(Replies::default);
            r.count += 1;
            r.mine |= p["mine"] == true;
            r.matched |= matches_post(p, text, q);
        }
    }
    counts
}
#[test]
fn thread_visibility_and_search() {
    let posts = serde_json::json!([{"body":"[Reply #12]\nMy response","mine":true,"handle":"Alex"},{"body":"[Reply #13]\nOther"}]);
    let rows = posts.as_array().unwrap();
    let index = reply_index(rows, "response");
    assert!(index["12"].matched && index["12"].mine && !index["13"].matched);
    assert!(reply_index(rows, "@alex")["12"].matched);
    assert!(!reply_index(rows, "reply #12")["12"].matched);
    assert!(Scope::Replied.includes(false, true, false));
    assert!(!Scope::Mine.includes(false, true, false));
    assert!(Scope::Mine.includes(true, false, false));
    assert!(!Scope::All.includes(true, true, true));
    assert!(Scope::Hidden.includes(false, false, true));
}
#[test]
fn counts_only_well_formed_replies() {
    let rows = serde_json::json!([{"body":"Topic"},{"body":"[Reply #13]\nFirst"},{"body":"[Reply #13]\nSecond"},{"body":"[Reply #x]\nOther"}]);
    let counts = reply_index(rows.as_array().unwrap(), "");
    assert_eq!(counts.len(), 1);
    assert_eq!(counts["13"].count, 2);
}

#[test]
fn forum_paging_and_refresh_preserve_reading_position() {
    let mut feed = Discussions::default();
    let a = serde_json::json!({"id":"tt1"});
    let b = serde_json::json!({"id":"tt2"});
    feed.reconcile(&[&a]);
    feed.boards[0].posts.push(serde_json::json!({"id":"7"}));
    feed.boards[0].loaded = true;
    feed.thread = Some(("tt1".into(), "7".into()));
    feed.reconcile(&[&b, &a]);
    assert!(feed.boards[1].loaded && !feed.boards[0].loaded);
    assert!(feed.thread.is_some());
    feed.refresh();
    assert!(!feed.boards[1].loaded);
    assert_eq!(feed.boards[1].posts[0]["id"], "7");
    feed.reconcile(&[&b]);
    assert!(feed.thread.is_none());
    assert!(feed.boards[0].posts.is_empty());
}
