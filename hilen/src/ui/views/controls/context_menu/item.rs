use super::{BADGE_GAP, BADGE_TEXT_SIZE, ContextMenu, ICON_GAP, ICON_SIZE, MenuStyle, PADDING, SIDE_PADDING};
use crate::{
    self as hilen,
    deps::refs::Weak,
    gm::color::CLEAR,
    image::{Tinted, ToImage, tint_svg},
    ui::{
        DynamicColor, ImageView, Label, Setup, TextAlignment, UIColor, ViewCallbacks, ViewData, ViewSubviews,
        ViewTouch, view,
    },
};

const CHECK_ICON: &[u8] = include_bytes!("../../../images/check.svg");

/// A row of a [`ContextMenu`]. Build with [`MenuItem::new`] or
/// [`MenuItem::separator`], then chain `icon`, `checked`, `disabled`,
/// `danger` and `badge`.
pub struct MenuItem {
    title:   String,
    action:  Option<Box<dyn FnMut() + Send>>,
    enabled: bool,
    danger:  bool,
    badges:  Vec<(String, UIColor)>,
    icon:    Option<String>,
    checked: Option<bool>,
}

impl MenuItem {
    pub fn new(title: impl ToString, action: impl FnMut() + Send + 'static) -> Self {
        Self {
            title:   title.to_string(),
            action:  Some(Box::new(action)),
            enabled: true,
            danger:  false,
            badges:  vec![],
            icon:    None,
            checked: None,
        }
    }

    /// A thin line between groups of items. Never selectable.
    pub fn separator() -> Self {
        Self {
            title:   String::new(),
            action:  None,
            enabled: false,
            danger:  false,
            badges:  vec![],
            icon:    None,
            checked: None,
        }
    }

    /// An icon in front of the title, the name of an SVG asset drawn in
    /// black, the way [`Tinted`] expects. It takes the color of the
    /// title, gray when disabled and red on a `danger` item. Once one
    /// item has an icon, every title in the menu moves right to line up.
    pub fn icon(mut self, name: impl ToString) -> Self {
        self.icon = Some(name.to_string());
        self
    }

    /// Marks the item as one choice of several. A checked item draws a
    /// check in front of its title, an unchecked one leaves the place
    /// empty, so the titles of all choices line up.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    /// A short colored text at the right edge of the row, for status like
    /// a dirty marker or an ahead count. Chain once per badge, they show
    /// in call order left to right.
    pub fn badge(mut self, text: impl ToString, color: impl Into<UIColor>) -> Self {
        self.badges.push((text.to_string(), color.into()));
        self
    }

    /// Grayed out, a tap on it does nothing and the menu stays open.
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    /// Red text for a destructive action.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub(super) fn is_separator(&self) -> bool {
        self.action.is_none()
    }
}

/// Which leading places the rows of one menu reserve, so every title
/// starts at the same x.
#[derive(Clone, Copy)]
pub(super) struct Leading {
    check: bool,
    icon:  bool,
}

impl Leading {
    pub(super) fn of(items: &[MenuItem]) -> Self {
        Self {
            check: items.iter().any(|item| item.checked.is_some()),
            icon:  items.iter().any(|item| item.icon.is_some()),
        }
    }

    /// Where the title starts inside a row.
    pub(super) fn title_x(self) -> f32 {
        let places = u8::from(self.check) + u8::from(self.icon);
        SIDE_PADDING + f32::from(places) * (ICON_SIZE + ICON_GAP)
    }
}

#[view]
pub struct MenuItemView {
    action:    Option<Box<dyn FnMut() + Send>>,
    enabled:   bool,
    badges:    Vec<Weak<Label>>,
    danger:    bool,
    icon_name: Option<String>,
    check:     Weak<ImageView>,
    icon:      Weak<ImageView>,
    style:     MenuStyle,
    menu:      Weak<ContextMenu>,

    #[init]
    pub(super) label: Label,
}

#[ui_proc::design_calls]
impl MenuItemView {
    pub fn title(&self) -> &str {
        self.label.text()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// The badge labels in visual order, left to right.
    pub fn badges(&self) -> &[Weak<Label>] {
        &self.badges
    }

    /// The check of a checked item, null otherwise.
    pub fn check(&self) -> Weak<ImageView> {
        self.check
    }

    /// The leading icon, null when the item has none.
    pub fn icon(&self) -> Weak<ImageView> {
        self.icon
    }

    /// Points the badges take at the right edge of the row, including the
    /// gap between the title and the first badge. Zero without badges.
    pub(super) fn badges_width(&self) -> f32 {
        self.badges
            .iter()
            .map(|badge| badge.content_size().width.ceil() + BADGE_GAP)
            .sum()
    }

    pub(super) fn fill(
        mut self: Weak<Self>,
        item: MenuItem,
        leading: Leading,
        style: &MenuStyle,
        menu: Weak<ContextMenu>,
    ) {
        self.style = *style;
        self.menu = menu;
        self.set_corner_radius(style.corner_radius - PADDING);
        self.label.set_text_size(style.text_size);
        if let Some(font) = style.font {
            self.label.set_font(font);
        }

        self.enabled = item.enabled;
        self.action = item.action;
        self.label.set_text(&item.title);
        self.label.place().tb(0).l(leading.title_x()).r(SIDE_PADDING);

        let mut x = SIDE_PADDING;
        if leading.check {
            if item.checked == Some(true) {
                self.check = self.leading_image(x);
            }
            x += ICON_SIZE + ICON_GAP;
        }
        if item.icon.is_some() {
            self.icon = self.leading_image(x);
        }
        self.icon_name = item.icon;

        let mut offset = SIDE_PADDING;
        for (text, color) in item.badges.iter().rev() {
            let badge = self.add_view::<Label>();
            badge
                .set_alignment(TextAlignment::Center)
                .set_text(text)
                .set_text_size(BADGE_TEXT_SIZE)
                .set_text_color(*color);
            let width = badge.content_size().width.ceil();
            badge.place().r(offset).center_y().size(width, style.item_height);
            offset += width + BADGE_GAP;
            self.badges.push(badge);
        }
        self.badges.reverse();

        self.danger = item.danger;
        self.label.set_text_color(self.text_color());
        self.tint_images();
    }

    fn text_color(&self) -> DynamicColor {
        if !self.enabled {
            self.style.disabled_text
        } else if self.danger {
            self.style.danger_text
        } else {
            self.style.text
        }
    }

    fn leading_image(self: Weak<Self>, x: f32) -> Weak<ImageView> {
        let image = self.add_view::<ImageView>();
        image.place().l(x).center_y().size(ICON_SIZE, ICON_SIZE);
        image
    }

    /// The icons are SVGs with the color written in, so a theme change
    /// has to tint them again, a label follows the theme by itself.
    fn tint_images(&self) {
        let color = self.text_color().resolve();

        if self.check.is_ok() {
            self.check.set_image(tint_svg(CHECK_ICON, "menu_check.svg", color));
        }

        if let Some(name) = &self.icon_name {
            self.icon.set_image(
                Tinted {
                    tint: color,
                    name: name.clone(),
                }
                .to_image(),
            );
        }
    }

    pub(super) fn tapped(mut self: Weak<Self>) {
        if !self.enabled {
            return;
        }

        // The menu is gone before the action runs, so an action that opens
        // another menu or a dialog never fights the one it came from.
        let Some(mut action) = self.action.take() else {
            return;
        };

        ContextMenu::dismiss_open();
        action();
    }
}

impl ViewCallbacks for MenuItemView {
    fn theme_changed(&mut self) {
        self.tint_images();
    }
}

impl Setup for MenuItemView {
    fn setup(self: Weak<Self>) {
        self.set_color(CLEAR);

        self.label.set_color(CLEAR).set_alignment(TextAlignment::Left);

        self.enable_touch();
        self.enable_hover();

        self.touch().hovered.val(self, move |hovered| {
            if self.enabled {
                self.menu.row_hovered(self, hovered);
            }
        });

        self.touch().up_inside.sub(self, move || self.tapped());
    }
}
