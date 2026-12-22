# Designs

The `design` feature builds views while the app runs, from the Rust lines of a design,
with no build. The lines are the same `add_view`, `place()` and setter calls as app code,
so a finished design goes into an app by copy. The code is `hilen/src/ui/design/`.

```rust
let root: WeakView = container;
build_design(root, source)?;
```

## What a design writes

- `let name = value;` and calls, 1 per statement. `self` is the root view.
- `parent.add_view::<Label>()` makes any view `#[view]` registered, also a view of the
  app. `Label::new()` makes one with no superview yet, for `add_subview` or a call like
  `NavigationView::with_view`.
- `view.place()` with every layout call, also the ones that name another view, like
  `anchor(Top, title, 12)` or `below(card, 8)`.
- Every public method of a view whose arguments the reader can make: numbers, bools,
  texts, colors, image names, lists `[a, b]`, pairs `(a, b)`, `Some(x)`, `None`, enum
  values like `TextAlignment::Center` or a bare `Top`, and ranges of whole numbers like
  `0..4` or `0..=3`, for byte ranges like the color runs of a label.
- `Color::hex("#1C1C1E")` and `DynamicColor::new(light, dark)`.
- A closure, `move || ...` or `move |on| ...`, for a method that takes one, like
  `on_tap`, and for an event field, like `switch.selected.val(...)`. A closure sees the
  variables made before it.

Anything else is an error that names its line: a loop, `if`, `match`, math, a macro, a
struct value like `Shadow { .. }`, an item like `fn`. A method whose argument the reader
cannot make answers with an error when a design calls it. A method that takes a closure
which must give back a value, like `set_tooltip_view`, is left out.

## How calls are found

- With `design` on, `#[view]` registers each view by its name with a `ctor`: its
  constructor and its public `Event` fields. It is the way `ui-tests` registers tests. A
  generic view registers nothing.
- `#[ui_proc::design_calls]` on an impl block or a trait registers its public methods. It
  maps each argument type to a type the reader builds: `impl ToLabel` to `String`,
  `impl Into<UIColor>` to `UIColor`, `impl IntoIterator<Item = T>` to `Vec`. A method
  with an argument it cannot map is left out, so the attribute never breaks a build.
  With `design` off it changes nothing.
- The engine marks every plain impl block of its views and the traits every view has,
  `ViewData`, `ViewFrame`, `ViewTouch`, `ViewSubviews`, `ViewTooltip`,
  `ViewAccessibility`, `ViewFocus`, `AddLabel` and `ViewController`. A new view gets the
  attribute on its impl blocks.
- `FromValue` and `IntoValue` convert with specialization. A type with no impl answers
  with an error at run time, not at the build.
- A design adds every view through a `WeakView`, which knows no type but `dyn View`, so an
  override of `add_subview` in 1 view is never called. A view that keeps the added views in
  a subview, like `ScrollView` in its content, names it in `ViewBase::added_views_go_to`.
- A call is looked up by the type of the view, then under `*` for the traits. The layout
  calls that name another view are called by hand in `placer.rs`, since their engine
  methods are generic over the type of that view.

## Files of a design

`design_files(source)` lists the texts passed to a call whose name holds `image` or
`icon`. The app gets their bytes and hands them to `add_design_file(name, bytes)` before
it builds the design. A name `lucide/<icon>.svg` is a Lucide icon. The bytes of an SVG go
into `svg_sources`, so a tinted icon finds them on every platform, and its
`currentColor` is written as black, so a tint colors it.

## Loading into a running app

`hilen-inspect load-ui design.rs` sends the lines and their files to an app built with
`inspect` and `design`. The app builds the design in a layer over its whole window,
`inspect/design.rs`, and `hilen-inspect load-ui --close` takes it away. The CLI reads a
path, fetches a url, and fetches a Lucide icon from the folder of Lucide on GitHub. A
load and a `screenshot` after it took 0.4 to 1 s on kotik, with no build.

## Tests

`Design build` builds a screen from text, taps a button and a switch whose closures
change it, and checks that an error names its line. `Design scroll` scrolls a design in a
`MovableView` on a page of an `ImageViewer`, the way Banda shows one.
`cargo test -p hilen --features design --lib ui::design` reads the subset and the files
of a design.
