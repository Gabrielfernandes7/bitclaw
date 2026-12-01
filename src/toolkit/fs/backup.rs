//! Backup do que a ferramenta vai sobrescrever ou remover, em `.brickbot/backup`.

use crate::core::error::Error;
use super::BACKUP_DIR;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

// Guarda `content` como `<caminho com / trocado por _>.<timestamp>.bak` e devolve o caminho dele,
// relativo ao projeto, para o diário de `/undo`.
pub(super) fn backup(root: &Path, rel: &str, content: &str) -> Result<String, Error> {
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| Error::Tool(e.to_string()))?.as_secs();
    let backup_name = format!("{}.{ts}.bak", rel.replace(['/', '\\'], "_"));
    let backup_dir = root.join(BACKUP_DIR);
    fs::create_dir_all(&backup_dir).map_err(|e| Error::Tool(e.to_string()))?;
    fs::write(backup_dir.join(&backup_name), content).map_err(|e| Error::Tool(e.to_string()))?;
    Ok(format!("{BACKUP_DIR}/{backup_name}"))
}
