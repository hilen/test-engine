//! The keys of a menu. Up and Down move a mark over the rows that can be
//! picked, Enter picks the marked row. The pointer moves the same mark, so
//! the keys go on from the row under it.

use super::{ContextMenu, MenuItemView};
#[cfg(tv)]
use crate::ui::{Focus, View};
use crate::{
    deps::refs::Weak,
    gm::color::CLEAR,
    ui::{NamedKey, UIColor, UIManager, ViewData},
};

impl ContextMenu {
    /// Marks the first row that can be picked, for a menu a key opened, so
    /// Enter alone picks that row.
    pub fn mark_first(self: Weak<Self>) {
        #[cfg(tv)]
        if Focus::active() {
            if let Some(row) = self.items.iter().find(|row| row.is_enabled()) {
                Focus::set(row.weak_view());
            }
            return;
        }
        self.set_marked(self.next_enabled(None, true));
    }

    /// The marked row, null while no row is marked.
    pub fn marked(&self) -> Weak<MenuItemView> {
        self.marked.and_then(|index| self.items.get(index).copied()).unwrap_or_default()
    }

    pub(super) fn bind_keys(self: Weak<Self>) {
        let keymap = UIManager::keymap();
        keymap.take(self, NamedKey::ArrowDown, move || self.step(true));
        keymap.take(self, NamedKey::ArrowUp, move || self.step(false));
        keymap.take(self, NamedKey::Enter, move || self.pick_marked());
    }

    /// The pointer came onto `row` or left it.
    pub(super) fn row_hovered(self: Weak<Self>, row: Weak<MenuItemView>, hovered: bool) {
        let index = self.items.iter().position(|item| item.raw() == row.raw());
        if hovered {
            self.set_marked(index);
        } else if index.is_some() && self.marked == index {
            self.set_marked(None);
        }
    }

    /// Keeps every arrow press, so a view under the menu, like the code
    /// editor that opened it, does not move with it.
    fn step(self: Weak<Self>, down: bool) -> bool {
        // On a TV the ring walks the rows.
        #[cfg(tv)]
        if Focus::active() {
            return false;
        }
        if let Some(next) = self.next_enabled(self.marked, down) {
            self.set_marked(Some(next));
        }
        true
    }

    fn pick_marked(self: Weak<Self>) -> bool {
        #[cfg(tv)]
        if Focus::active() {
            return false;
        }
        let row = self.marked();
        if row.is_null() {
            return false;
        }
        row.tapped();
        true
    }

    /// The next row after `from` that can be picked. With no row marked,
    /// Down starts at the top and Up at the bottom. None at the end.
    fn next_enabled(&self, from: Option<usize>, down: bool) -> Option<usize> {
        let enabled = |index: &usize| self.items[*index].is_enabled();
        let count = self.items.len();
        match (from, down) {
            (None, true) => (0..count).find(enabled),
            (None, false) => (0..count).rev().find(enabled),
            (Some(at), true) => (at + 1..count).find(enabled),
            (Some(at), false) => (0..at).rev().find(enabled),
        }
    }

    fn set_marked(mut self: Weak<Self>, index: Option<usize>) {
        if self.marked == index {
            return;
        }
        let old = self.marked();
        if old.is_ok() {
            old.set_color(CLEAR);
        }
        self.marked = index;
        let new = self.marked();
        if new.is_ok() {
            new.set_color(UIColor::from(self.style.highlight));
        }
    }
}
