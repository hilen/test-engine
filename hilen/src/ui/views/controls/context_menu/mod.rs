use std::ops::Deref;

#[cfg(tv)]
use crate::ui::ViewFocus;
use crate::{
    self as hilen,
    deps::refs::{Own, Weak},
    gm::{
        color::{BLACK, CLEAR, Color, WHITE},
        flat::{Point, Rect},
    },
    ui::{
        BlurTail, BlurView, Container, DrawingView, DynamicColor, FillRule, Font, Input, NamedKey, Setup,
        Shadow, StrokeStyle, TailEdge, Touch, TouchStack, UIManager, VectorPath, View, ViewCallbacks,
        ViewData, ViewFrame, ViewSubviews, ViewTouch, view,
    },
    window::slots::WindowLock,
};

mod item;
mod keys;

use item::Leading;
pub use item::{MenuItem, MenuItemView};

const BACKGROUND: DynamicColor = DynamicColor::new(WHITE, Color::rgb(0.173, 0.173, 0.18));
const BORDER: DynamicColor = DynamicColor::new(Color::rgb(0.82, 0.82, 0.84), Color::rgb(0.33, 0.33, 0.35));
const TEXT: DynamicColor = DynamicColor::new(BLACK, WHITE);
const DISABLED_TEXT: DynamicColor =
    DynamicColor::new(Color::rgb(0.557, 0.557, 0.576), Color::rgb(0.443, 0.443, 0.467));
const DANGER_TEXT: DynamicColor =
    DynamicColor::new(Color::rgb(1.0, 0.231, 0.188), Color::rgb(1.0, 0.271, 0.227));
const HIGHLIGHT: DynamicColor = DynamicColor::new(Color::rgb(0.93, 0.93, 0.94), Color::rgb(0.27, 0.27, 0.29));

const ITEM_HEIGHT: f32 = 28.0;
const SEPARATOR_HEIGHT: f32 = 9.0;
const TEXT_SIZE: f32 = 14.0;
const BADGE_TEXT_SIZE: f32 = 11.0;
const BADGE_GAP: f32 = 6.0;
const PADDING: f32 = 4.0;
const SIDE_PADDING: f32 = 8.0;
const MIN_WIDTH: f32 = 160.0;
const CORNER_RADIUS: f32 = 8.0;
const ICON_SIZE: f32 = 16.0;
const ICON_GAP: f32 = 8.0;
const ANCHOR_GAP: f32 = 4.0;

/// How a [`ContextMenu`] looks. [`MenuStyle::default`] is the plain menu
/// that follows the system theme, the one the `ContextMenu::show` calls
/// open. A menu with its own look, like one over a video, takes the
/// default, changes the fields it needs and opens through the style:
///
/// ```ignore
/// let style = MenuStyle { blur: 16.0, ..MenuStyle::default() };
/// style.show_above(items, button, MenuAlign::Right);
/// ```
#[derive(Clone, Copy)]
pub struct MenuStyle {
    /// The fill of the menu. With a `blur` it tints the blurred picture,
    /// so a half clear color lets what is under the menu show through.
    pub background:    DynamicColor,
    /// Blurs what is under the menu by this radius in points. Zero draws
    /// no blur.
    pub blur:          f32,
    pub border:        DynamicColor,
    /// Zero draws no border.
    pub border_width:  f32,
    /// The line of [`MenuItem::separator`].
    pub separator:     DynamicColor,
    pub text:          DynamicColor,
    pub disabled_text: DynamicColor,
    pub danger_text:   DynamicColor,
    /// The marked row, under the pointer or reached with the arrow keys.
    pub highlight:     DynamicColor,
    pub corner_radius: f32,
    pub item_height:   f32,
    pub text_size:     f32,
    /// The font of the titles, the default font when `None`.
    pub font:          Option<Weak<Font>>,
    pub shadow:        bool,
    /// The height of an arrow on the edge of the menu that faces the
    /// anchor of a `show_above` or `show_below` call, with its tip at the
    /// middle of the anchor. It is twice as wide as it is tall. Zero draws
    /// none. A menu with an arrow and a blur draws no shadow.
    pub arrow:         f32,
}

impl Default for MenuStyle {
    fn default() -> Self {
        Self {
            background:    BACKGROUND,
            blur:          0.0,
            border:        BORDER,
            border_width:  1.0,
            separator:     BORDER,
            text:          TEXT,
            disabled_text: DISABLED_TEXT,
            danger_text:   DANGER_TEXT,
            highlight:     HIGHLIGHT,
            corner_radius: CORNER_RADIUS,
            item_height:   ITEM_HEIGHT,
            text_size:     TEXT_SIZE,
            font:          None,
            shadow:        true,
            arrow:         0.0,
        }
    }
}

impl MenuStyle {
    /// [`ContextMenu::show_at_cursor`] with this look.
    pub fn show_at_cursor(self, items: Vec<MenuItem>) -> Weak<ContextMenu> {
        self.show(items, UIManager::cursor_position())
    }

    /// [`ContextMenu::show`] with this look.
    pub fn show(self, items: Vec<MenuItem>, at: Point) -> Weak<ContextMenu> {
        ContextMenu::present(items, Placement::At(at), &self)
    }

    /// [`ContextMenu::show_below`] with this look.
    pub fn show_below(
        self,
        items: Vec<MenuItem>,
        anchor: impl Deref<Target = impl View + ?Sized>,
        align: MenuAlign,
    ) -> Weak<ContextMenu> {
        ContextMenu::present(items, Placement::Below(*anchor.absolute_frame(), align), &self)
    }

    /// [`Self::show_below`] at a frame in screen points instead of a view.
    pub fn show_below_frame(self, items: Vec<MenuItem>, anchor: Rect, align: MenuAlign) -> Weak<ContextMenu> {
        ContextMenu::present(items, Placement::Below(anchor, align), &self)
    }

    /// [`Self::show_above`] at a frame in screen points instead of a view,
    /// for an anchor that is no single view, like the middle of a button
    /// together with the top of a bar over it.
    pub fn show_above_frame(self, items: Vec<MenuItem>, anchor: Rect, align: MenuAlign) -> Weak<ContextMenu> {
        ContextMenu::present(items, Placement::Above(anchor, align), &self)
    }

    /// [`ContextMenu::show_above`] with this look.
    pub fn show_above(
        self,
        items: Vec<MenuItem>,
        anchor: impl Deref<Target = impl View + ?Sized>,
        align: MenuAlign,
    ) -> Weak<ContextMenu> {
        ContextMenu::present(items, Placement::Above(*anchor.absolute_frame(), align), &self)
    }
}

static OPEN: WindowLock<Weak<ContextMenu>> = WindowLock::new();

/// Which edge of the anchor view a menu from [`ContextMenu::show_below`]
/// or [`ContextMenu::show_above`] lines up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAlign {
    Left,
    Right,
    /// The middle of the menu over the middle of the anchor, the place
    /// for a menu with an arrow.
    Center,
}

impl MenuAlign {
    /// The left edge of a menu `width` wide lined up with `anchor`.
    fn x(self, anchor: Rect, width: f32) -> f32 {
        match self {
            Self::Left => anchor.x(),
            Self::Right => anchor.max_x() - width,
            Self::Center => anchor.x() + (anchor.width() - width) / 2.0,
        }
    }
}

#[derive(Clone, Copy)]
enum Placement {
    At(Point),
    Below(Rect, MenuAlign),
    Above(Rect, MenuAlign),
}

/// A floating list of actions anchored at a point, usually the cursor,
/// or under or over a view, like a button's dropdown. One column, separators,
/// icons, checks, disabled items, a danger tint, no submenus.
/// Dismissed by a tap outside, Escape, or picking an item. Up and Down
/// move a mark over the rows, the pointer moves the same mark, and Enter
/// picks the marked row. Only one is open at a time, opening another
/// closes the first.
///
/// Open it from a view's `secondary` touch event, which is a right click
/// on desktop and in the browser and a long press on a touch screen.
#[view]
pub struct ContextMenu {
    items:      Vec<Weak<MenuItemView>>,
    style:      MenuStyle,
    /// The row the pointer or the arrow keys are on, an index of `items`.
    marked:     Option<usize>,
    /// The edge with the arrow, `None` for a menu without one.
    arrow_edge: Option<TailEdge>,
    /// The panel and its arrow with a blur, null without a blur.
    blur:       Weak<BlurView>,
    /// The arrow of a menu without a blur, null otherwise.
    arrow:      Weak<DrawingView>,
}

#[ui_proc::design_calls]
impl ContextMenu {
    /// Opens at the last known cursor or touch position.
    pub fn show_at_cursor(items: Vec<MenuItem>) -> Weak<Self> {
        MenuStyle::default().show_at_cursor(items)
    }

    /// `at` is an absolute screen position in points. The menu opens with
    /// its top left corner there and slides back inside the screen when
    /// it would not fit.
    pub fn show(items: Vec<MenuItem>, at: Point) -> Weak<Self> {
        MenuStyle::default().show(items, at)
    }

    /// Opens just under `anchor`, with the `align` edge of the menu on the
    /// same edge of the anchor, so a menu from a button at the right of a
    /// toolbar grows to the left and covers nothing beside the button.
    /// Slides back inside the screen when it would not fit.
    pub fn show_below(
        items: Vec<MenuItem>,
        anchor: impl Deref<Target = impl View + ?Sized>,
        align: MenuAlign,
    ) -> Weak<Self> {
        MenuStyle::default().show_below(items, anchor, align)
    }

    /// Opens just over `anchor`, the bottom edge of the menu a gap above
    /// the top edge of the anchor, for a button in a bar at the bottom of
    /// the window, where a menu under the button would slide up over it.
    /// `align` works like in [`Self::show_below`]. Slides back inside the
    /// screen when it would not fit.
    pub fn show_above(
        items: Vec<MenuItem>,
        anchor: impl Deref<Target = impl View + ?Sized>,
        align: MenuAlign,
    ) -> Weak<Self> {
        MenuStyle::default().show_above(items, anchor, align)
    }

    fn present(items: Vec<MenuItem>, placement: Placement, style: &MenuStyle) -> Weak<Self> {
        Self::dismiss_open();

        let backdrop = Container::new();
        backdrop.set_color(CLEAR);
        backdrop.set_z_position(UIManager::MENU_Z_OFFSET);

        let menu = Own::new(Self::default());
        menu.set_z_position(UIManager::MENU_Z_OFFSET - UIManager::subview_z_offset());
        let weak = menu.weak();

        let mut backdrop = UIManager::root_view().add_subview_to_root(backdrop);
        backdrop.set_label("Context menu backdrop");
        backdrop.place().back();

        // The layer goes up before anything registers a touch, a view
        // joins the top layer that holds it at registration time.
        TouchStack::push_layer(backdrop);
        backdrop.enable_touch();
        backdrop.touch().began.sub(Self::dismiss_open);
        // A right press outside closes the menu and goes on to the view
        // under it, which opens its own menu with the same press.
        backdrop.touch().secondary.val(backdrop, move |mut touch: Touch| {
            // The closed backdrop lives until the frame ends and its
            // touch would move to the layer below. Out first, or the
            // press comes back to this handler while it still runs.
            backdrop.disable_touch();
            Self::dismiss_open();
            touch.position = UIManager::cursor_position();
            Input::offer_to_views(&mut touch);
        });

        backdrop.add_subview(menu);
        weak.fill(items, placement, style);

        UIManager::keymap().add(weak, NamedKey::Escape, Self::dismiss_open);
        weak.bind_keys();

        *OPEN.get_mut() = weak;

        weak
    }

    /// The menu on screen, null when none is open.
    pub fn open() -> Weak<Self> {
        **OPEN
    }

    pub fn dismiss_open() {
        let menu = **OPEN;

        if menu.is_null() {
            return;
        }

        *OPEN.get_mut() = Weak::default();
        menu.dismiss();
    }

    pub fn items(&self) -> &[Weak<MenuItemView>] {
        &self.items
    }

    fn dismiss(self: Weak<Self>) {
        let mut backdrop = *self.superview();
        TouchStack::pop_layer(backdrop);
        backdrop.remove_from_superview();
    }

    fn fill(mut self: Weak<Self>, items: Vec<MenuItem>, placement: Placement, style: &MenuStyle) {
        self.style = *style;
        self.arrow_edge = match placement {
            _ if style.arrow <= 0.0 => None,
            Placement::At(_) => None,
            Placement::Below(..) => Some(TailEdge::Top),
            Placement::Above(..) => Some(TailEdge::Bottom),
        };
        let arrow = if self.arrow_edge.is_some() {
            style.arrow
        } else {
            0.0
        };
        // The rows start under an arrow on the top edge.
        let top = if self.arrow_edge == Some(TailEdge::Top) {
            arrow
        } else {
            0.0
        };

        // The fill goes in first, so the rows draw over it.
        if self.arrow_edge.is_some() {
            self.paint_with_arrow(top, arrow);
        } else {
            self.paint();
        }

        let leading = Leading::of(&items);
        let mut y = top + PADDING;
        let mut width: f32 = MIN_WIDTH;

        for item in items {
            if item.is_separator() {
                let line = self.add_view::<Container>();
                line.set_color(style.separator);
                line.place().t(y + (SEPARATOR_HEIGHT / 2.0).floor()).lr(SIDE_PADDING).h(1);
                y += SEPARATOR_HEIGHT;
                continue;
            }

            let view = self.add_view::<MenuItemView>();
            view.fill(item, leading, style, self);
            view.place().t(y).lr(PADDING).h(style.item_height);
            width = width.max(
                leading.title_x()
                    + view.label.content_size().width
                    + view.badges_width()
                    + SIDE_PADDING
                    + PADDING * 2.0,
            );
            y += style.item_height;

            self.items.push(view);
        }

        let height = y + PADDING + arrow - top;
        let width = width.ceil();

        self.place().custom(move |rect: &mut Rect| {
            let screen = UIManager::root_view().frame().size;
            let anchor_middle = match placement {
                Placement::At(at) => at.x,
                Placement::Below(anchor, _) | Placement::Above(anchor, _) => anchor.center().x,
            };
            let at = match placement {
                Placement::At(at) => at,
                Placement::Below(anchor, align) => {
                    Point::new(align.x(anchor, width), anchor.max_y() + ANCHOR_GAP)
                }
                Placement::Above(anchor, align) => {
                    Point::new(align.x(anchor, width), anchor.y() - ANCHOR_GAP - height)
                }
            };
            let x = at.x.min(screen.width - width).max(0.0).round();
            let y = at.y.min(screen.height - height).max(0.0).round();
            *rect = Rect::new(x, y, width, height);
            self.point_arrow(anchor_middle - x, width, height);
        });
    }

    /// A menu without an arrow is one rounded view, with a blur behind
    /// its rows when the style has one.
    fn paint(self: Weak<Self>) {
        let style = self.style;
        self.set_border_color(style.border)
            .set_border_width(style.border_width)
            .set_corner_radius(style.corner_radius);
        if style.shadow {
            self.set_shadow(Shadow::default());
        }

        if style.blur > 0.0 {
            self.set_color(CLEAR);
            let blur = self.add_view::<BlurView>();
            blur.set_blur_radius(style.blur);
            blur.set_color(style.background).set_corner_radius(style.corner_radius);
            blur.place().back();
        } else {
            self.set_color(style.background);
        }
    }

    /// The menu itself stays clear, its frame holds the panel and the
    /// arrow. With a blur both are one `BlurView` with a tail, so they
    /// share 1 blur and 1 outline. Without one the panel is a rounded view
    /// and the arrow a triangle over its edge.
    fn paint_with_arrow(mut self: Weak<Self>, top: f32, arrow: f32) {
        let style = self.style;
        self.set_color(CLEAR);

        if style.blur > 0.0 {
            let blur = self.add_view::<BlurView>();
            blur.set_blur_radius(style.blur);
            blur.set_color(style.background)
                .set_border_color(style.border)
                .set_border_width(style.border_width)
                .set_corner_radius(style.corner_radius);
            blur.place().back();
            self.blur = blur;
            return;
        }

        let panel = self.add_view::<Container>();
        panel
            .set_color(style.background)
            .set_border_color(style.border)
            .set_border_width(style.border_width)
            .set_corner_radius(style.corner_radius);
        if style.shadow {
            panel.set_shadow(Shadow::default());
        }
        panel.place().lr(0).t(top).b(arrow - top);

        self.arrow = self.add_view::<DrawingView>();
        self.paint_arrow();
    }

    /// The triangle of a menu without a blur, in its own frame. Its base
    /// goes as deep as the border into the panel, so it covers the border
    /// line there and the panel and the arrow read as one shape.
    fn paint_arrow(&self) {
        let (Some(edge), true) = (self.arrow_edge, self.arrow.is_ok()) else {
            return;
        };
        let style = self.style;
        let half = style.arrow;
        let height = style.arrow + style.border_width;
        let (base, tip) = match edge {
            TailEdge::Bottom => (0.0, height),
            TailEdge::Top => (height, 0.0),
        };

        let drawing = self.arrow;
        drawing.remove_all_paths();
        let shape = VectorPath::polygon([(0.0, base), (half * 2.0, base), (half, tip)]);
        drawing.add_fill(&shape, style.background.resolve(), FillRule::NonZero);
        if style.border_width > 0.0 {
            let sides = VectorPath::polyline([(0.0, base), (half, tip), (half * 2.0, base)]);
            drawing.add_stroke(
                &sides,
                style.border.resolve(),
                StrokeStyle::width(style.border_width),
            );
        }
    }

    /// Moves the tip of the arrow to `middle`, from the left edge of the
    /// menu, kept clear of the rounded corners.
    fn point_arrow(self: Weak<Self>, middle: f32, width: f32, height: f32) {
        let Some(edge) = self.arrow_edge else {
            return;
        };
        let style = self.style;
        let half = style.arrow;
        let inset = style.corner_radius + half;
        let middle = if width > inset * 2.0 {
            middle.clamp(inset, width - inset)
        } else {
            width / 2.0
        };

        if self.blur.is_ok() {
            let blur = self.blur;
            blur.set_tail(Some(BlurTail {
                edge,
                x: middle,
                width: half * 2.0,
                height: style.arrow,
            }));
        }

        if self.arrow.is_ok() {
            let depth = style.arrow + style.border_width;
            let y = match edge {
                TailEdge::Bottom => height - style.arrow - style.border_width,
                TailEdge::Top => 0.0,
            };
            self.arrow.set_frame((middle - half, y, half * 2.0, depth));
        }
    }
}

impl ViewCallbacks for ContextMenu {
    /// The triangle holds resolved colors, a rounded view follows the
    /// theme by itself.
    fn theme_changed(&mut self) {
        self.paint_arrow();
    }
}

impl Setup for ContextMenu {
    fn setup(self: Weak<Self>) {
        // The menu itself swallows touches, so a tap on the padding does
        // not fall through to the backdrop and dismiss. The ring of a
        // remote walks the rows, the panel around them is no place for it.
        self.enable_touch();
        #[cfg(tv)]
        self.set_key_focus(false);
    }
}
