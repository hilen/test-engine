use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::{Weak, manage::DataManager},
    ui::{
        Button, Container, Image, ImageViewer, ImageViewerRequest, Label, ModalView, MovableView, NamedKey,
        Rect, ScrollView, Setup, UIManager, View, ViewData, ViewFrame, ViewSubviews, ViewTest, WeakView,
        build_design, view,
    },
    ui_test::{
        checkpoint, inject_named_key, inject_scroll, inject_touches, inject_trackpad_scroll,
        system_input::wait_until,
    },
};
use image::{ExtendedColorType, ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder};

/// A design taller than its panel, its content in a scroll view.
const DESIGN: &str = r##"self.set_color(Color::hex("#1c1e1b"));
let scroll = self.add_view::<ScrollView>();
scroll.place().lr(0).tb(0);
scroll.set_content_height(2000);
let top = scroll.add_view::<Label>();
top.set_text("Top").set_text_size(20).set_text_color(Color::hex("#f1e9d2"));
top.place().t(20).lr(16).h(40);
let field = scroll.add_view::<NumberField>();
field.set_range(8.0, 32.0).set_value(16.0);
field.place().t(80).l(16).w(112);
let button = scroll.add_view::<Button>();
button.set_text("Press me");
button.place().t(140).l(16).size(160, 44);
button.on_tap(move || button.set_text("Pressed"));
let middle = scroll.add_view::<Label>();
middle.set_text("Middle").set_text_size(20).set_text_color(Color::hex("#f1e9d2"));
middle.place().t(420).lr(16).h(40);
let bottom = scroll.add_view::<Label>();
bottom.set_text("Bottom").set_text_size(20).set_text_color(Color::hex("#f1e9d2"));
bottom.place().t(1940).lr(16).h(40);
"##;

/// Cuts off the part of a design that does not fit the panel.
#[view]
struct DesignPanel {}

impl Setup for DesignPanel {
    fn setup(self: Weak<Self>) {}

    fn clips_to_bounds(&self) -> bool {
        true
    }
}

/// A design in a movable panel on the first page of an `ImageViewer`, and a
/// picture on the second. The wheel, a trackpad, a finger and the scroll bar
/// all move the views of the design, not only the scroll offset: a design
/// that kept them outside the content of its scroll view moved the bar alone.
#[view]
struct DesignScroll {
    viewer: Weak<ImageViewer>,
    panel:  Weak<MovableView<DesignPanel>>,
    error:  Option<String>,

    #[init]
    status: Label,
}

impl Setup for DesignScroll {
    fn setup(self: Weak<Self>) {
        self.status.set_text("the page under the viewer").set_text_size(20);
        self.status.place().lrb(0).h(44);
    }
}

/// A png in 2 colors, so a zoom shows.
fn picture() -> Vec<u8> {
    let picture = RgbaImage::from_fn(600, 400, |x, _| {
        Rgba(if x < 300 {
            [224, 49, 49, 255]
        } else {
            [28, 126, 214, 255]
        })
    });
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(picture.as_raw(), 600, 400, ExtendedColorType::Rgba8)
        .expect("a png of plain pixels encodes");
    png
}

/// The first view of the type under `root`, at any depth, that `wanted`
/// picks.
fn find<V: View + 'static>(root: WeakView, wanted: fn(&V) -> bool) -> Option<Weak<V>> {
    if let Some(found) = root.downcast_view::<V>().filter(|view| wanted(view)) {
        return Some(found);
    }
    root.subviews().iter().find_map(|sub| find(sub.weak_view(), wanted))
}

impl DesignScroll {
    fn open(self: Weak<Self>) {
        from_main(move || {
            let mut this = self;
            let request = ImageViewerRequest::new(2, 0, move |page| {
                let mut this = self;
                if page.index() == 1 {
                    page.show_image(Image::load(&picture(), "design scroll picture"));
                    return;
                }
                let Some(card) = page.add_view::<Container>() else {
                    return;
                };
                let panel = card.add_view::<MovableView<DesignPanel>>();
                panel.set_title("Drag the corner to resize");
                panel.place().t(12).b(12).center_x().w(390);
                this.panel = panel;
                let root: WeakView = panel.target_view;
                this.error = build_design(root, DESIGN).err().map(|error| error.to_string());
            });
            this.viewer = ImageViewer::prepare_modally_with_input(request);
        });
    }

    fn scroll(self: Weak<Self>) -> Weak<ScrollView> {
        find::<ScrollView>(self.panel.target_view, |_| true).expect("the design has a scroll view")
    }

    /// Where the label with the text "Top" is on the screen.
    fn top_label(self: Weak<Self>) -> f32 {
        find::<Label>(self.panel.target_view, |label| label.text() == "Top")
            .expect("the design has the label")
            .absolute_frame()
            .y()
    }

    fn button_text(self: Weak<Self>) -> String {
        from_main(move || {
            find::<Button>(self.panel.target_view, |button| {
                button.text().starts_with("Press")
            })
            .map_or_else(String::new, |button| button.text().to_string())
        })
    }

    /// Runs `input` and says what is wrong when the views of the design did
    /// not move up with the scroll offset.
    fn moved_up(self: Weak<Self>, how: &str, input: impl FnOnce()) -> Option<String> {
        self.to_start();
        let (label, offset) =
            from_main(move || (self.top_label(), self.scroll().get_scroll_content_offset()));
        input();
        let settled = wait_until("the scroll ends", move || !self.scroll().is_scrolling());
        wait_for_next_frame();
        let (label, offset) = from_main(move || {
            (
                self.top_label() - label,
                self.scroll().get_scroll_content_offset() - offset,
            )
        });
        let right = settled.is_ok() && offset < -50.0 && (label - offset).abs() < 1.0;
        (!right).then(|| format!("{how}: the offset moved by {offset}, the label by {label}"))
    }

    fn frame(self: Weak<Self>) -> Rect {
        wait_for_next_frame();
        from_main(move || *self.panel.absolute_frame())
    }

    /// The panel takes its own touches with a design that scrolls in it: the
    /// button is pressed, the bar moves the panel and the corner resizes it.
    fn check_panel(self: Weak<Self>) -> Result<()> {
        self.to_start();
        inject_touches("200 238 b\n200 238 e");
        ensure!(self.button_text() == "Pressed", "the button took no tap");
        checkpoint("the button of the design is pressed")?;

        let before = self.frame();
        inject_touches("300 56 b\n290 66 m\n270 86 m\n270 86 e");
        let after = self.frame();
        ensure!(
            (after.x() - before.x() + 30.0).abs() < 1.0 && (after.y() - before.y() - 30.0).abs() < 1.0,
            "the bar moved the panel from {before:?} to {after:?}"
        );
        ensure!(
            (after.height() - before.height()).abs() < 1.0,
            "the move changed the size"
        );
        checkpoint("the bar moved the panel left and down by 30")?;

        // At the end of the design the scroll bar lies under the corner, and
        // the content that a finger drags lies there everywhere.
        inject_touches("300 300 m");
        inject_scroll(-5000);
        for (how, inset, finger) in [
            ("the mouse in the middle", 10.0, false),
            ("the mouse at the right edge", 4.0, false),
            ("a finger", 10.0, true),
        ] {
            let before = self.frame();
            let (x, y) = (before.max_x() - inset, before.max_y() - 8.0);
            let (to_x, to_y) = (x - 40.0, y - 80.0);
            from_main(move || UIManager::set_drag_scrolling(finger));
            inject_touches(format!("{x} {y} b\n{to_x} {to_y} m\n{to_x} {to_y} e"));
            from_main(|| UIManager::set_drag_scrolling(false));
            let after = self.frame();
            ensure!(
                (after.width() - before.width() + 40.0).abs() < 1.0
                    && (after.height() - before.height() + 80.0).abs() < 1.0,
                "{how} dragged the corner from {before:?} to {after:?}"
            );
        }
        checkpoint("the corner made the panel smaller 3 times")
    }

    /// The other page keeps its own input: the wheel zooms the picture, and
    /// the left arrow goes back to a design that scrolls again. The way there
    /// is the button, on a TV build an arrow goes to the views of the design.
    fn check_pages(self: Weak<Self>) -> Result<()> {
        inject_touches("566 300 b\n566 300 e");
        wait_until("the next button went to the picture", move || {
            self.viewer.page_index() == 1
        })?;
        inject_touches("300 300 m");
        inject_scroll(200);
        let zoom = from_main(move || self.viewer.zoom());
        ensure!(zoom > 1.2, "the wheel left the zoom of the picture at {zoom}");
        checkpoint("the wheel zoomed the picture in")?;

        inject_named_key(NamedKey::ArrowLeft);
        wait_until("the left arrow went back to the design", move || {
            self.viewer.page_index() == 0
        })?;
        wait_for_next_frame();
        let wrong = self.moved_up("the wheel after a step there and back", || inject_scroll(-300));
        ensure!(wrong.is_none(), "{wrong:?}");
        checkpoint("back on the design, the wheel moved it up by 300")
    }

    fn to_start(self: Weak<Self>) {
        from_main(move || {
            self.scroll().set_content_offset(0);
        });
        wait_for_next_frame();
    }
}

impl ViewTest for DesignScroll {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        view.open();
        let error = from_main(move || view.error.clone());
        ensure!(error.is_none(), "the design did not build: {error:?}");
        wait_for_next_frame();
        checkpoint("the design at its start, Top, a number field and a button")?;

        let mut wrong = Vec::new();

        inject_touches("300 420 m");
        wrong.extend(view.moved_up("the wheel", || inject_scroll(-300)));
        checkpoint("the wheel moved the design up by 300")?;

        // Over the number field, whose text field scrolls too.
        inject_touches("150 174 m");
        wrong.extend(view.moved_up("the wheel over the number field", || inject_scroll(-300)));

        inject_touches("300 420 m");
        wrong.extend(view.moved_up("a trackpad", || inject_trackpad_scroll(-300)));

        from_main(|| UIManager::set_drag_scrolling(true));
        wrong.extend(view.moved_up("a finger", || {
            inject_touches("300 420 b\n300 380 m\n300 320 m\n300 220 m\n300 220 e");
        }));
        checkpoint("a finger dragged the design up")?;
        from_main(|| UIManager::set_drag_scrolling(false));

        wrong.extend(view.moved_up("the scroll bar", || {
            inject_touches("490 120 b\n490 200 m\n490 560 m\n490 560 e");
        }));
        checkpoint("the scroll bar is at the end, Bottom shows")?;

        ensure!(
            wrong.is_empty(),
            "the design did not scroll:\n{}",
            wrong.join("\n")
        );

        view.check_panel()?;
        view.check_pages()
    }
}
