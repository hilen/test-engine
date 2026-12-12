use crate::ui::design::{design_files, source::parse};

const DESIGN: &str = r##"let title = self.add_view::<Label>();
title.set_text("Desk lamp").set_text_size(30);
title.place().t(20).lr(16);
let off = self.add_view::<Button>();
off.set_icon("lucide/power.svg");
off.on_tap(move || title.set_text("Off"));
self.set_color(DynamicColor::new(Color::hex("#F4F4F7"), Color::hex("#161618")));
"##;

#[test]
fn a_design_of_calls_and_closures_reads() {
    assert_eq!(parse(DESIGN).map(|stmts| stmts.len()), Ok(7));
}

#[test]
fn a_loop_names_its_line() {
    let error =
        parse("let a = self.add_view::<Label>();\n\nfor i in 0..3 {}\n").expect_err("a loop is refused");
    assert_eq!(error.line, 3);
    assert!(error.message.contains("loop"), "{}", error.message);
}

#[test]
fn math_and_macros_are_refused() {
    let math = parse("let a = 1 + 2;").expect_err("math is refused");
    assert!(math.message.contains("math"), "{}", math.message);
    let text = parse(r#"self.set_text(format!("{}", 1));"#).expect_err("a macro is refused");
    assert!(text.message.contains("macro"), "{}", text.message);
}

#[test]
fn a_syntax_error_names_its_line() {
    let error =
        parse("let a = self.add_view::<Label>();\nlet b = ;\n").expect_err("a broken line is refused");
    assert_eq!(error.line, 2);
}

#[test]
fn the_files_of_a_design_are_its_image_and_icon_texts() {
    let source = r#"let picture = self.add_view::<ImageView>();
picture.set_image("/tmp/a.png");
let button = self.add_view::<Button>();
button.on_tap(move || button.set_icon("lucide/power.svg"));
button.set_text("lucide/not-a-file.svg");
"#;
    assert_eq!(
        design_files(source),
        Ok(vec!["/tmp/a.png".to_string(), "lucide/power.svg".to_string()])
    );
}
