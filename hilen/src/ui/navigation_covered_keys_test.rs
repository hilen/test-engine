use std::sync::atomic::{AtomicU32, Ordering};

use anyhow::{Result, ensure};

use crate::{
    self as hilen,
    deps::{
        hreads::from_main,
        refs::{Own, Weak},
    },
    ui::{
        Button, Color, Label, NamedKey, NavigationView, Setup, UIManager, View, ViewController, ViewData,
        ViewSubviews, ViewTest, view,
    },
    ui_test::{checkpoint, inject_key, inject_named_key, inject_touches, system_input::wait_until},
};

static FIRST_K: AtomicU32 = AtomicU32::new(0);
static FIRST_ESCAPE: AtomicU32 = AtomicU32::new(0);
static PUSHED_K: AtomicU32 = AtomicU32::new(0);

fn count(counter: &AtomicU32) -> u32 {
    counter.load(Ordering::Relaxed)
}

fn add(counter: &AtomicU32) {
    counter.fetch_add(1, Ordering::Relaxed);
}

/// The first page binds K with `take` and Escape with `add`. While a
/// pushed page covers it, both are silent: K goes on to the pushed page
/// and Escape only leaves it. On top again the first page hears both.
#[view]
struct NavigationCoveredKeys {
    #[init]
    title: Label,
    heard: Label,
    push:  Button,
}

impl Setup for NavigationCoveredKeys {
    fn setup(self: Weak<Self>) {
        self.set_color(Color::rgb(0.85, 0.3, 0.3));
        self.title.set_text("first page").set_text_size(24);
        self.title.place().lrt(0).h(80);
        self.heard.set_text_size(20);
        self.heard.place().lr(0).t(90).h(40);
        self.show();

        self.push.set_text("push").set_color(Color::rgb(0.95, 0.95, 0.95));
        self.push.place().center().size(220, 64);
        self.push.on_tap(move || self.navigation().push(CoveringPage::new()));

        let keymap = UIManager::keymap();
        keymap.take(self, 'k', move || {
            add(&FIRST_K);
            self.show();
            true
        });
        keymap.add(self, NamedKey::Escape, move || {
            add(&FIRST_ESCAPE);
            self.show();
        });
    }
}

impl NavigationCoveredKeys {
    fn show(self: Weak<Self>) {
        self.heard.set_text(format!(
            "first page heard K {}, Escape {}",
            count(&FIRST_K),
            count(&FIRST_ESCAPE)
        ));
    }
}

/// The page pushed over the first one. It counts its own K.
#[view]
struct CoveringPage {
    #[init]
    title: Label,
    heard: Label,
}

impl Setup for CoveringPage {
    fn setup(self: Weak<Self>) {
        self.set_color(Color::rgb(0.3, 0.45, 0.85));
        self.title.set_text("pushed page").set_text_size(24);
        self.title.place().lrt(0).h(80);
        self.heard.set_text_size(20);
        self.heard.place().lr(0).t(90).h(40);
        self.show();
        UIManager::keymap().add(self, 'k', move || {
            add(&PUSHED_K);
            self.show();
        });
    }
}

impl CoveringPage {
    fn show(self: Weak<Self>) {
        self.heard.set_text(format!("pushed page heard K {}", count(&PUSHED_K)));
    }
}

impl ViewTest for NavigationCoveredKeys {
    fn make_root(view: Own<Self>) -> Own<dyn View> {
        NavigationView::with_view(view)
    }

    fn before_start() {
        for counter in [&FIRST_K, &FIRST_ESCAPE, &PUSHED_K] {
            counter.store(0, Ordering::Relaxed);
        }
    }

    fn perform_test(view: Weak<Self>) -> Result<()> {
        let nav = from_main(move || view.navigation());

        inject_key('k');
        expect(1, 0, 0)?;
        checkpoint("on top, the first page heard K")?;

        inject_touches("300 300 b\n300 300 e");
        wait_until("the page was pushed", move || depth(nav) == 2)?;
        inject_key('k');
        expect(1, 0, 1)?;
        checkpoint("covered, K reached only the pushed page")?;

        inject_named_key(NamedKey::Escape);
        wait_until("Escape popped the page", move || depth(nav) == 1)?;
        expect(1, 0, 1)?;
        checkpoint("Escape left the pushed page, the first page heard no Escape")?;

        inject_key('k');
        inject_named_key(NamedKey::Escape);
        expect(2, 1, 1)?;
        ensure!(depth(nav) == 1, "an Escape on the first page changed the stack");
        checkpoint("on top again, the first page heard K and Escape")
    }
}

fn depth(nav: Weak<NavigationView>) -> usize {
    from_main(move || nav.subviews().len())
}

fn expect(first_k: u32, first_escape: u32, pushed_k: u32) -> Result<()> {
    let heard = (count(&FIRST_K), count(&FIRST_ESCAPE), count(&PUSHED_K));
    ensure!(
        heard == (first_k, first_escape, pushed_k),
        "the first page heard K {} and Escape {}, the pushed page K {}, expected {first_k}, {first_escape} and {pushed_k}",
        heard.0,
        heard.1,
        heard.2
    );
    Ok(())
}
