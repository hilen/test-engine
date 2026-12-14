use anyhow::{Result, ensure};
#[cfg(any(feature = "tv", tvos))]
use hilen::ui::Focus;
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{ContextMenu, Label, MenuAlign, MenuItem, NamedKey, Setup, ViewData, ViewTest, view},
    ui_test::{checkpoint, inject_named_key},
};
#[cfg(any(desktop, wasm))]
use hilen::{
    ui::{Container, ViewFrame, ViewSubviews},
    ui_test::inject_touches,
};

/// A menu walked with the keys and no key focus ring, the way a computer
/// has it. Down marks the first row that can be picked and skips a line
/// and a gray row, Up goes back, the ends hold. The pointer moves the same
/// mark, and Enter picks the marked row. A menu an app opened with a key
/// marks its first row, so Enter alone picks it.
#[view]
struct ContextMenuKeys {
    picked:  String,
    /// A moved pointer draws nothing, the dot shows where it is.
    #[cfg(any(desktop, wasm))]
    pointer: Weak<Container>,

    #[init]
    anchor: Label,
    state:  Label,
}

impl Setup for ContextMenuKeys {
    fn setup(mut self: Weak<Self>) {
        self.picked = "nothing".into();

        self.anchor.set_text("the menu opens under this label").set_text_size(20);
        self.anchor.set_color("#cfd8e3").set_corner_radius(10);
        self.anchor.place().tl(40).size(360, 60);

        self.state.set_text_size(20);
        self.state.place().lrb(10).h(40);

        // The z of the engine's own touch marks, set before it is added.
        #[cfg(any(desktop, wasm))]
        {
            let pointer = Container::new();
            pointer.set_z_position(0.1);
            pointer.set_color("#e0457b").set_corner_radius(7).set_size(14, 14);
            pointer.set_hidden(true);
            self.pointer = self.add_subview(pointer);
        }
    }
}

impl ContextMenuKeys {
    fn open_menu(self: Weak<Self>) -> Weak<ContextMenu> {
        let menu = from_main(move || {
            let mut view = self;
            let item =
                move |title: &'static str| MenuItem::new(title, move || view.picked = title.to_string());
            let items = vec![
                item("First"),
                MenuItem::separator(),
                item("Second").disabled(),
                item("Third"),
            ];
            ContextMenu::show_below(items, self.anchor, MenuAlign::Left)
        });
        wait_for_next_frame();
        menu
    }

    /// The title of the marked row, `none` with no row marked or no menu.
    fn marked(self: Weak<Self>) -> String {
        from_main(move || {
            let menu = ContextMenu::open();
            let row = if menu.is_ok() {
                menu.marked()
            } else {
                Weak::default()
            };
            let name = if row.is_ok() {
                row.title().to_string()
            } else {
                "none".to_string()
            };
            self.state.set_text(format!("marked: {name}, picked: {}", self.picked));
            name
        })
    }

    fn press(self: Weak<Self>, key: NamedKey, expected: &str) -> Result<()> {
        inject_named_key(key);
        wait_for_next_frame();
        let marked = self.marked();
        ensure!(
            marked == expected,
            "after {key:?} the mark is on {marked}, expected {expected}"
        );
        Ok(())
    }

    fn enter(self: Weak<Self>, expected: &str) -> Result<()> {
        inject_named_key(NamedKey::Enter);
        wait_for_next_frame();
        ensure!(
            from_main(|| ContextMenu::open().is_null()),
            "Enter left the menu open"
        );
        let picked = from_main(move || self.picked.clone());
        ensure!(picked == expected, "Enter picked {picked}, expected {expected}");
        self.marked();
        Ok(())
    }

    #[cfg(any(desktop, wasm))]
    fn move_pointer(self: Weak<Self>, x: f32, y: f32) {
        from_main(move || {
            self.pointer.set_hidden(false);
            self.pointer.set_center((x, y));
        });
        inject_touches(format!("{x} {y} m"));
        wait_for_next_frame();
        wait_for_next_frame();
    }

    /// The pointer goes off the menu, to the empty right of the window.
    #[cfg(any(desktop, wasm))]
    fn pointer_away(self: Weak<Self>) {
        self.move_pointer(560.0, 300.0);
    }
}

impl ViewTest for ContextMenuKeys {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        // With the ring of a TV the ring walks a menu, see `Key focus menu`.
        #[cfg(any(feature = "tv", tvos))]
        from_main(|| Focus::set_enabled(false));
        #[cfg(any(desktop, wasm))]
        view.pointer_away();

        view.open_menu();
        ensure!(view.marked() == "none", "a menu opened by a tap marked a row");
        checkpoint("the menu is open, no row is marked")?;

        view.press(NamedKey::ArrowDown, "First")?;
        checkpoint("Down marked First")?;
        view.press(NamedKey::ArrowDown, "Third")?;
        checkpoint("Down skipped the line and the gray Second, Third is marked")?;
        view.press(NamedKey::ArrowDown, "Third")?;
        view.press(NamedKey::ArrowUp, "First")?;
        view.press(NamedKey::ArrowUp, "First")?;
        checkpoint("Up went back to First, the ends hold")?;

        #[cfg(any(desktop, wasm))]
        {
            let third = from_main(|| ContextMenu::open().items()[2].absolute_frame().center());
            view.move_pointer(third.x, third.y);
            ensure!(view.marked() == "Third", "the pointer on Third did not mark it");
            checkpoint("the pointer is on Third and marked it")?;
            view.press(NamedKey::ArrowUp, "First")?;
            checkpoint("Up went on from the row under the pointer to First")?;
            view.pointer_away();
        }

        view.enter("First")?;
        checkpoint("Enter picked First and closed the menu")?;

        let menu = view.open_menu();
        from_main(move || menu.mark_first());
        ensure!(view.marked() == "First", "mark_first marked no row");
        checkpoint("the app marked the first row of a new menu")?;
        view.press(NamedKey::ArrowDown, "Third")?;
        view.enter("Third")?;
        checkpoint("Down and Enter picked Third")?;

        #[cfg(any(feature = "tv", tvos))]
        from_main(|| Focus::set_enabled(true));
        Ok(())
    }
}
