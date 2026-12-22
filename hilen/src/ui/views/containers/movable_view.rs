//! A panel the user moves by its title bar and resizes by the triangle in
//! its bottom right corner. The content is `target_view`, under the bar.

use std::ops::{Deref, DerefMut};

use plat::Platform;
use ui_proc::view;

use crate::{
    deps::refs::{Weak, weak_from_ref},
    gm::{color::Color, flat::Point},
    ui::{
        Anchor::Top, DrawingView, DynamicColor, Label, Setup, TextAlignment, Touch, TouchStack, UIColor,
        View, ViewCallbacks, ViewData, ViewFrame, ViewSubviews, ViewTouch, view::depth_order,
    },
};

/// The look of a panel the app did not style. The light values are the ones
/// the panel always had, the dark ones keep it readable in a dark app.
const BAR: DynamicColor = DynamicColor::new(Color::hex("#FFFFFF"), Color::hex("#2A2D33"));
const TITLE: DynamicColor = DynamicColor::new(Color::hex("#000000"), Color::hex("#F2F2F4"));
const CORNER: DynamicColor = DynamicColor::new(Color::hex("#444444"), Color::hex("#9A9AA0"));

/// The smallest size a drag of the corner leaves.
const SMALLEST: f32 = 100.0;

/// Where the pointer is on the screen, in the points `view` lays out in. The
/// position in `view` itself does not do for a drag that moves `view`: it is
/// measured from the last layout, so several moves in 1 frame would each add
/// the whole way again.
fn pointer(view: Weak<impl View + ?Sized>, touch: Touch) -> Point {
    view.__base_view().draw_frame().origin + touch.position
}

#[view]
pub struct MovableView<T: View + Default + 'static> {
    pub target_view: Weak<T>,

    /// From the pointer to what the drag moves, the origin of the panel or
    /// its size.
    grab:         Point,
    corner_color: Option<DynamicColor>,

    #[init]
    title_label: Label,
    corner_view: DrawingView,
}

impl<T: View + Default + 'static> Setup for MovableView<T> {
    fn setup(mut self: Weak<Self>) {
        self.title_label.set_alignment(TextAlignment::Center);
        self.title_label.set_text_color(TITLE).set_color(BAR).place().lrt(0).h(40);
        self.title_label.enable_touch();

        self.title_label.touch().began.val(move |touch| {
            self.place().clear();
            self.grab = self.frame().origin - pointer(self.title_label, touch);
        });

        self.title_label.touch().moved.val(move |touch| {
            self.set_position(pointer(self.title_label, touch) + self.grab);
        });

        self.target_view = self.add_view();
        self.target_view.place().lrb(0).anchor(Top, self.title_label, 0);

        let corner_size = if Platform::MOBILE { 50 } else { 28 };

        self.corner_view.place().size(corner_size, corner_size).br(0);
        self.corner_view.enable_touch();
        self.corner_view.size_changed().sub(move || self.paint_corner());

        self.corner_view.touch().began.val(move |touch| {
            // A scroll view under the corner gets the press first, its bar
            // or its content would take the drag.
            TouchStack::release_scrolls(touch.id);
            self.place().clear();
            self.grab = self.size().into_point() - pointer(self.corner_view, touch);
        });

        self.corner_view.touch().moved.val(move |touch| {
            let new_size = pointer(self.corner_view, touch) + self.grab;
            let new_size = new_size.clamp(SMALLEST, SMALLEST).into_size();
            self.set_size(new_size.width, new_size.height);
        });
        depth_order::set_raise(&*self.corner_view, 1);
    }
}

impl<T: View + Default + 'static> ViewCallbacks for MovableView<T> {
    /// The corner is resolved for the theme when it is drawn, a theme change
    /// has to draw it again.
    fn theme_changed(&mut self) {
        self.paint_corner();
    }
}

impl<T: View + Default> MovableView<T> {
    pub fn title(&self) -> &str {
        self.title_label.text()
    }

    pub fn set_title(&self, title: &str) {
        let this = weak_from_ref(self);
        this.title_label.set_text(title);
    }

    /// The fill of the title bar.
    pub fn set_bar_color(&self, color: impl Into<UIColor>) -> &Self {
        self.title_label.set_color(color);
        self
    }

    pub fn set_title_color(&self, color: impl Into<UIColor>) -> &Self {
        self.title_label.set_text_color(color);
        self
    }

    /// The fill of the triangle in the corner that resizes the panel.
    pub fn set_corner_color(&self, color: DynamicColor) -> &Self {
        let mut this = weak_from_ref(self);
        this.corner_color = Some(color);
        self.paint_corner();
        self
    }

    /// The triangle of the corner: the right edge, the bottom edge and the
    /// line between their far ends.
    fn paint_corner(&self) {
        self.corner_view.remove_all_paths();
        let size = self.corner_view.size();
        if size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        self.corner_view.add_path(
            [
                Point::new(size.width, 0.0),
                Point::new(size.width, size.height),
                Point::new(0.0, size.height),
            ],
            self.corner_color.unwrap_or(CORNER).resolve(),
        );
    }
}

impl<T: View + Default + 'static> Deref for MovableView<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.target_view.deref()
    }
}

impl<T: View + Default + 'static> DerefMut for MovableView<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.target_view.deref_mut()
    }
}
