use std::str::from_utf8;

use crate::{
    image::{Image, svg_sources},
    ui::design::source::{DesignError, Expr, ExprKind, Stmt, StmtKind, parse},
};

/// The files a design names: every text passed to a call whose name holds
/// `image` or `icon`, like `set_image("/tmp/shot.png")` or
/// `set_icon("lucide/mail.svg", color)`. An app gets their bytes and hands
/// them to `add_design_file` before it builds the design.
pub fn design_files(source: &str) -> Result<Vec<String>, DesignError> {
    let mut files = Vec::new();
    for stmt in &parse(source)? {
        stmt_files(stmt, &mut files);
    }
    Ok(files)
}

fn stmt_files(stmt: &Stmt, files: &mut Vec<String>) {
    match &stmt.kind {
        StmtKind::Let(_, expr) | StmtKind::Expr(expr) => expr_files(expr, files),
    }
}

fn expr_files(expr: &Expr, files: &mut Vec<String>) {
    match &expr.kind {
        ExprKind::Method {
            receiver, name, args, ..
        } => {
            expr_files(receiver, files);
            if name.contains("image") || name.contains("icon") {
                for arg in args {
                    if let ExprKind::Str(text) = &arg.kind
                        && !files.contains(text)
                    {
                        files.push(text.clone());
                    }
                }
            }
            for arg in args {
                expr_files(arg, files);
            }
        }
        ExprKind::Call { args, .. } | ExprKind::List(args) => {
            for arg in args {
                expr_files(arg, files);
            }
        }
        ExprKind::Field { base, .. } | ExprKind::Neg(base) => expr_files(base, files),
        ExprKind::Closure { body, .. } => {
            for stmt in body {
                stmt_files(stmt, files);
            }
        }
        ExprKind::Str(_)
        | ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Path(_)
        | ExprKind::Range { .. } => {}
    }
}

/// Keeps the bytes of a file a design names under that name, so its image
/// and icon calls find it. A Lucide SVG draws with `currentColor`, which
/// is written as black here, so a tint gives the icon its color.
pub fn add_design_file(name: &str, bytes: &[u8]) -> Result<(), String> {
    let black = from_utf8(bytes)
        .ok()
        .filter(|text| text.contains("currentColor"))
        .map(|text| text.replace("currentColor", "#000000").into_bytes());
    let bytes = black.as_deref().unwrap_or(bytes);
    svg_sources::store(name, bytes);
    Image::try_from_file_data(bytes, name).map_err(|error| format!("{name} is no picture: {error}"))?;
    Ok(())
}
