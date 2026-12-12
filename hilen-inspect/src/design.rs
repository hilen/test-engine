use std::{fs, path::PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine, engine::general_purpose::STANDARD};
use hilen::{
    inspect::protocol::{Client, DesignFile, UIRequest},
    net::download,
    ui::design_files,
};

use super::send;

const LUCIDE: &str = "https://raw.githubusercontent.com/lucide-icons/lucide/main/icons/";

/// Sends the lines of a design and the files it names to the app, which
/// builds it over its window, or takes the design away with `close`.
pub(super) async fn load_ui(client: &Client, file: Option<PathBuf>, close: bool) -> Result<()> {
    if close {
        send(client, UIRequest::CloseDesign.into()).await?;
        println!("closed");
        return Ok(());
    }
    let Some(file) = file else {
        bail!("name the file of the design, or pass --close");
    };
    let source = fs::read_to_string(&file).with_context(|| format!("cannot read {}", file.display()))?;
    let names = design_files(&source).map_err(|error| anyhow!("{}: {error}", file.display()))?;
    let mut files = Vec::new();
    for name in names {
        let bytes = file_bytes(&name).await?;
        files.push(DesignFile {
            data: STANDARD.encode(bytes),
            name,
        });
    }
    let count = files.len();
    send(client, UIRequest::LoadDesign { source, files }.into())
        .await
        .with_context(|| format!("{} did not build", file.display()))?;
    println!("loaded {}, {count} files", file.display());
    Ok(())
}

/// A name `lucide/<icon>.svg` is an icon of Lucide, an `http` or `https`
/// address is fetched, and anything else is a path here.
async fn file_bytes(name: &str) -> Result<Vec<u8>> {
    if let Some(icon) = name.strip_prefix("lucide/") {
        return download(format!("{LUCIDE}{icon}"))
            .await
            .with_context(|| format!("no Lucide icon {icon}"));
    }
    if name.starts_with("http://") || name.starts_with("https://") {
        return download(name).await.with_context(|| format!("cannot fetch {name}"));
    }
    let path = match name.strip_prefix("~/") {
        Some(rest) => dirs::home_dir().context("no home folder")?.join(rest),
        None => PathBuf::from(name),
    };
    fs::read(&path).with_context(|| format!("cannot read {}", path.display()))
}
