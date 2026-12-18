use crate::{
    Board, Route,
    after_dark::{self, Cover, MINT, MUTED, PINK, TEXT, action, artwork, label},
    blog::TextField,
    cards::{self, Teaser},
};
use crabtime_domain::blog::Document;
use crabtime_stdb_client::PublishedPost;
use gpui::{Context, Div, Entity, FontWeight, Window, div, prelude::*, px, rgb};
use std::collections::HashMap;

struct Article {
    row: PublishedPost,
    view: Option<Entity<TextField>>,
    searchable: String,
    excerpt: String,
    metadata: String,
}

impl Article {
    fn teaser(&self, track: usize) -> Teaser<'_> {
        Teaser {
            title: &self.row.title,
            metadata: &self.metadata,
            excerpt: &self.excerpt,
            track,
        }
    }
}

#[derive(Default)]
pub(super) struct Reader {
    articles: Vec<Article>,
}

impl Reader {
    pub(crate) fn teasers(&self) -> impl Iterator<Item = (u128, Teaser<'_>)> {
        self.articles
            .iter()
            .enumerate()
            .map(|(track, article)| (article.row.id, article.teaser(track)))
    }

    pub fn sync(&mut self, posts: &[PublishedPost], cx: &mut Context<Board>) {
        let mut previous: HashMap<_, _> = self.articles.drain(..).map(|a| (a.row.id, a)).collect();
        for row in posts {
            if let Some(article) = previous.remove(&row.id).filter(|a| a.row == *row) {
                self.articles.push(article);
                continue;
            }
            let doc = Document::decode(&row.document).ok();
            let body = doc.as_ref().map_or_else(String::new, |doc| {
                doc.blocks
                    .iter()
                    .map(|block| {
                        block
                            .spans
                            .iter()
                            .map(|span| span.text.as_str())
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            });
            let words = body.split_whitespace().count();
            let minutes = words.div_ceil(220).max(1);
            let date = row
                .published_at
                .to_chrono_date_time()
                .map(|date| date.format("%b %e, %Y").to_string());
            let metadata = date.map_or_else(
                |_| format!("{minutes} MIN READ"),
                |date| format!("{date}  /  {minutes} MIN READ"),
            );
            let excerpt = short_excerpt(&body, 126);
            self.articles.push(Article {
                row: row.clone(),
                view: doc.map(|doc| cx.new(|cx| TextField::article(&row.title, &doc, cx))),
                searchable: format!("{}\n{body}", row.title).to_lowercase(),
                excerpt,
                metadata,
            });
        }
    }
}

fn short_excerpt(body: &str, limit: usize) -> String {
    let collapsed = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let prefix: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        format!("{}…", prefix.trim_end())
    } else {
        prefix
    }
}

impl Board {
    pub(super) fn render_home(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let width = f32::from(window.viewport_size().width);
        let compact = width < 600.;
        let headline = (width * 0.116).clamp(45., 94.);
        let hero = div()
            .relative()
            .overflow_hidden()
            .rounded_md()
            .border_1()
            .border_color(rgb(0x914362))
            .bg(rgb(after_dark::NIGHT))
            .child(div().absolute().inset_0().child(artwork(Cover::Hero)))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .items_start()
                    .justify_center()
                    .gap_3()
                    .min_h(px(if compact { 358. } else { 430. }))
                    .p(px(if compact { 20. } else { 42. }))
                    .child(div().flex().items_center().gap_2()
                        .child(div().size(px(6.)).rounded_full().bg(rgb(MINT)))
                        .child(label("INDEPENDENT JOURNAL  /  AFTER HOURS")))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(headline))
                            .line_height(px(headline * 0.95))
                            .child("TUNE IN.")
                            .child(div().text_color(rgb(PINK)).child("TRIP OUT.")),
                    )
                    .child(
                        div()
                            .max_w(px(340.))
                            .text_color(rgb(TEXT))
                            .child("A journal from the other side of midnight. Long reads, late thoughts, and beautiful static."),
                    )
                    .child(
                        div()
                            .mt_2()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .when_some(self.reader.articles.first(), |el, article| {
                                let id = article.row.id;
                                el.child(action("home-latest", "Read the latest ↗", true, true,
                                    cx.listener(move |board, _, _, cx| board.navigate(Route::Article(id), cx))))
                            })
                            .child(action("home-archive", "Browse archive", false, true,
                                cx.listener(|board, _, _, cx| board.navigate(Route::Archive, cx)))),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(hero)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .px_4()
                    .py_2()
                    .border_y_1()
                    .border_color(rgb(after_dark::EDGE))
                    .bg(rgb(0x26132d))
                    .child(label("// CRABTIME FM"))
                    .child(label("NO DEAD AIR   /   ALWAYS AFTER DARK")),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .mt_2()
                    .child(
                        div().child(label("// THE FEED")).child(
                            div()
                                .text_3xl()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Latest transmissions."),
                        ),
                    )
                    .child(action(
                        "feed-archive",
                        "All posts ↗",
                        false,
                        true,
                        cx.listener(|board, _, _, cx| board.navigate(Route::Archive, cx)),
                    )),
            )
            .when(self.reader.articles.is_empty(), |el| {
                el.child(self.empty_feed())
            })
            .child(Self::read_cards(self.reader.teasers().take(3), width, cx))
    }

    pub(super) fn render_archive(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let query = self.search.read(cx).text();
        let normalized = query.trim().to_lowercase();
        let articles = self
            .reader
            .articles
            .iter()
            .enumerate()
            .filter(|(_, article)| article.searchable.contains(&normalized))
            .map(|(track, article)| (article.row.id, article.teaser(track)))
            .collect::<Vec<_>>();
        let count = articles.len();
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                after_dark::panel()
                    .child(label("// THE BACK CATALOG"))
                    .child(
                        div()
                            .text_size(px(43.))
                            .line_height(px(50.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("The archive."),
                    )
                    .child(
                        div()
                            .text_color(rgb(MUTED))
                            .child("Every transmission. Find something worth staying up for."),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w(px(0.)).child(self.search.clone()))
                    .child(action(
                        "clear-archive",
                        "Clear",
                        false,
                        !query.is_empty(),
                        cx.listener(|board, _, window, cx| {
                            board
                                .search
                                .update(cx, |search, cx| search.clear(window, cx));
                        }),
                    )),
            )
            .child(label(format!(
                "{count} {}",
                if count == 1 { "POST" } else { "POSTS" }
            )))
            .when(self.reader.articles.is_empty(), |el| {
                el.child(self.empty_feed())
            })
            .when(count == 0 && !self.reader.articles.is_empty(), |el| {
                el.child(after_dark::panel().child("No posts match that search."))
            })
            .child(Self::read_cards(
                articles.into_iter(),
                f32::from(window.viewport_size().width),
                cx,
            ))
    }

    pub(super) fn render_article(&self, id: u128, cx: &mut Context<Self>) -> Div {
        let back = action(
            "article-back",
            "← The archive",
            false,
            true,
            cx.listener(|board, _, _, cx| board.navigate(Route::Archive, cx)),
        );
        let content = match self
            .reader
            .articles
            .iter()
            .find(|article| article.row.id == id)
        {
            Some(article) => after_dark::panel()
                .flex()
                .flex_col()
                .gap_4()
                .child(label(format!("TRANSMISSION  /  {}", article.metadata)))
                .child(match &article.view {
                    Some(view) => after_dark::article_type().child(view.clone()),
                    None => div()
                        .child(article.row.title.clone())
                        .child("This post uses an unsupported document format."),
                }),
            None if self.rows.is_none() => self.empty_feed(),
            None => after_dark::panel()
                .child(label("// LOST SIGNAL"))
                .child("That post could not be found."),
        };
        after_dark::article_column()
            .flex()
            .flex_col()
            .items_start()
            .gap_4()
            .child(
                div().flex().flex_wrap().gap_2().child(back).when_some(
                    self.navigation
                        .as_ref()
                        .and_then(|navigation| (navigation.link)(Route::Article(id))),
                    |el, link| {
                        el.child(action(
                            "article-copy-link",
                            "Copy link",
                            false,
                            self.reader
                                .articles
                                .iter()
                                .any(|article| article.row.id == id),
                            move |_, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(link.clone()))
                            },
                        ))
                    },
                ),
            )
            .child(
                div()
                    .h(px(113.))
                    .w_full()
                    .overflow_hidden()
                    .rounded_md()
                    .child(artwork(Cover::Track(1))),
            )
            .child(content.w_full())
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(MINT))
                    .child("// END OF TRANSMISSION"),
            )
    }

    fn empty_feed(&self) -> Div {
        after_dark::panel()
            .text_color(rgb(MUTED))
            .child(if self.rows.is_some() {
                "No published posts yet. The airwaves are quiet."
            } else if self.status == "Offline" {
                "The journal is offline. Check the connection and reopen the app."
            } else {
                "Tuning in to the journal…"
            })
    }

    fn read_cards<'a>(
        articles: impl Iterator<Item = (u128, Teaser<'a>)>,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        cards::grid(
            width,
            articles.map(|(id, teaser)| {
                teaser.card(
                    format!("CT / {:02}", teaser.track + 1),
                    div().child(action(
                        format!("read-{id:x}"),
                        "Read transmission ↗",
                        false,
                        true,
                        cx.listener(move |board, _, _, cx| board.navigate(Route::Article(id), cx)),
                    )),
                )
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excerpts_collapse_block_spacing_and_truncate_at_char_boundaries() {
        assert_eq!(short_excerpt("  Crab 🦀\n after dark ", 6), "Crab 🦀…");
        assert_eq!(short_excerpt("  a \t b  ", 10), "a b");
    }
}
