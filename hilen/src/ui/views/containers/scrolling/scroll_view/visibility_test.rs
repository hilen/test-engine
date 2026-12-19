use anyhow::Result;

use crate::{
    self as hilen,
    deps::{
        hreads::{from_main, wait_for_next_frame},
        refs::Weak,
    },
    gm::color::WHITE,
    ui::{ScrollView, Setup, ViewData, ViewTest, view},
    ui_test::{check_colors, inject_scroll, inject_scroll_x, inject_touches, set_record_probe_count},
};

#[view]
struct ScrollBarVisibility {
    #[init]
    scroll: ScrollView,
}

impl Setup for ScrollBarVisibility {
    fn setup(self: Weak<Self>) {
        self.scroll.place().tl(0).size(300, 300);
        self.scroll.set_color(WHITE);
        self.scroll.set_content_size((600, 600));
    }
}

impl ViewTest for ScrollBarVisibility {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        set_record_probe_count(12);
        wait_for_next_frame();
        from_main(move || {
            let scroll = view.scroll;
            assert!(scroll.bar_at((80, 296).into()).is_some());
            assert!(scroll.bar_at((296, 80).into()).is_some());
            scroll.set_horizontal_scrollbar_visible(false);
        });
        wait_for_next_frame();
        check_colors(VERTICAL)?;
        from_main(move || {
            let scroll = view.scroll;
            assert!(scroll.bar_at((80, 296).into()).is_none());
            assert!(scroll.bar_at((296, 80).into()).is_some());
            scroll.set_vertical_scrollbar_visible(false);
        });
        wait_for_next_frame();
        inject_touches("150 150 m");
        inject_scroll_x(-40);
        inject_scroll(-60);
        from_main(move || {
            let scroll = view.scroll;
            assert_eq!(scroll.content_offset_x(), -40.0);
            assert_eq!(scroll.get_scroll_content_offset(), -60.0);
            assert!(scroll.bar_at((296, 80).into()).is_none());
            scroll.set_horizontal_scrollbar_visible(true);
        });
        wait_for_next_frame();
        check_colors(HORIZONTAL)?;
        from_main(move || {
            assert!(view.scroll.bar_at((80, 296).into()).is_some());
            assert!(view.scroll.bar_at((296, 80).into()).is_none());
        });
        Ok(())
    }
}

const VERTICAL: &str = r"
   4    4 - #ffffff
 296    8 - #a6a6a6
 296   76 - #a6a6a6
 296  112 - #a6a6a6
 296  144 - #a6a6a6
 116  148 - #ffffff
 592  216 - #597c95
 156  288 - #ffffff
   8  296 - #ffffff
 300  300 - #597c95
   4  592 - #597c95
 592  592 - #597c95
";

const HORIZONTAL: &str = r"
   4    4 - #ffffff
 592    4 - #597c95
 296    8 - #ffffff
 148  116 - #ffffff
   4  152 - #ffffff
  24  296 - #a6a6a6
  60  296 - #a6a6a6
  96  296 - #a6a6a6
 164  296 - #a6a6a6
 300  300 - #597c95
 224  592 - #597c95
 592  592 - #597c95
";
