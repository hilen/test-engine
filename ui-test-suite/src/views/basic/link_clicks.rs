use anyhow::Result;
use hilen::{
    Platform,
    dispatch::from_main,
    refs::Weak,
    ui::{Button, Label, LinkClick, Modifiers, MouseButton, Setup, ViewFrame, ViewLink, ViewTest, view},
    ui_test::{checkpoint, inject_click, inject_modifiers, inject_touches},
};

const PAGE: &str = "forum/12";
const SITE: &str = "https://example.com/mods";

/// A middle click, or a click with Cmd or Ctrl held, on a view with a link
/// opens the link and taps nothing. A path of the page has a tab only in a
/// browser, so elsewhere a Cmd click on it is a plain tap.
#[view]
struct LinkClicks {
    page_taps: usize,
    site_taps: usize,
    opened:    Vec<String>,

    #[init]
    title: Label,
    page:  Button,
    site:  Button,
    taps:  Label,
    last:  Label,
}

impl LinkClicks {
    fn paint(self: Weak<Self>) {
        self.taps
            .set_text(format!("taps: page {}, site {}", self.page_taps, self.site_taps));
        let last = self.opened.last().map_or("none", String::as_str);
        self.last.set_text(format!("opened {}, last {last}", self.opened.len()));
    }
}

impl Setup for LinkClicks {
    fn setup(self: Weak<Self>) {
        LinkClick::set_opens(false);
        LinkClick::on_click(self, move |link| {
            let mut this = self;
            this.opened.push(link);
            this.paint();
        });

        self.title.set_frame((20, 20, 560, 30));
        self.title.set_text_size(24).set_text("middle and Cmd clicks on links");

        self.page.set_frame((60, 80, 480, 80));
        self.page.set_text(format!("page link {PAGE}"));
        self.page.set_link(PAGE);
        self.page.on_tap(move || {
            let mut this = self;
            this.page_taps += 1;
            this.paint();
        });

        self.site.set_frame((60, 190, 480, 80));
        self.site.set_text("site link example.com/mods");
        self.site.set_link(SITE);
        self.site.on_tap(move || {
            let mut this = self;
            this.site_taps += 1;
            this.paint();
        });

        self.taps.set_frame((20, 300, 560, 30));
        self.taps.set_text_size(24);
        self.last.set_frame((20, 340, 560, 30));
        self.last.set_text_size(24);
        self.paint();
    }
}

impl ViewTest for LinkClicks {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        inject_click(300, 120, MouseButton::Middle);
        inject_click(300, 230, MouseButton::Middle);
        from_main(move || {
            assert_eq!(view.opened, [PAGE, SITE]);
            assert_eq!(
                (view.page_taps, view.site_taps),
                (0, 0),
                "a middle click tapped a link"
            );
        });
        checkpoint("middle clicks opened both links, 0 taps")?;

        inject_modifiers(Modifiers::META);
        inject_click(300, 230, MouseButton::Left);
        // Pressed on the site link and let go on the page link.
        inject_touches("300 230 b\n300 120 e");
        inject_click(300, 120, MouseButton::Left);
        inject_modifiers(Modifiers::empty());
        from_main(move || {
            if Platform::WASM {
                assert_eq!(view.opened, [PAGE, SITE, SITE, PAGE]);
                assert_eq!((view.page_taps, view.site_taps), (0, 0));
            } else {
                assert_eq!(view.opened, [PAGE, SITE, SITE]);
                assert_eq!(
                    (view.page_taps, view.site_taps),
                    (1, 0),
                    "a Cmd click on a path of the page is a plain tap outside a browser"
                );
            }
        });
        checkpoint("Cmd clicks opened the site link, the page link only in a browser")?;

        let taps_before = from_main(move || view.page_taps);
        inject_click(300, 120, MouseButton::Left);
        inject_click(300, 230, MouseButton::Left);
        from_main(move || {
            assert_eq!((view.page_taps, view.site_taps), (taps_before + 1, 1));
            assert_eq!(view.opened.len(), if Platform::WASM { 4 } else { 3 });
        });
        checkpoint("plain clicks tapped both links and opened nothing")?;

        LinkClick::set_opens(true);
        Ok(())
    }
}
