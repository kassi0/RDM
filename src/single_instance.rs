use anyhow::Context;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};

use std::sync::Mutex;

const ALERT_TITLE: &str = "Remote Access Manager";
const ALERT_MESSAGE: &str = "Já existe uma instância do Remote Access Manager em execução.\n\nVerifique a bandeja do sistema (Systray) ou a barra de tarefas.";

static ACTIVE_GUARD: Mutex<Option<SingleInstanceGuard>> = Mutex::new(None);

/// Mantém uma trava exclusiva do sistema operacional enquanto a instância
/// principal estiver ativa (incluindo minimizada no Systray).
pub struct SingleInstanceGuard {
    _file: File,
}

pub fn hold_global(guard: SingleInstanceGuard) {
    if let Ok(mut slot) = ACTIVE_GUARD.lock() {
        *slot = Some(guard);
    }
}

pub fn release_global() {
    if let Ok(mut slot) = ACTIVE_GUARD.lock() {
        let _ = slot.take();
    }
}

pub fn lock_file_path() -> PathBuf {
    crate::config::AppConfig::project_dirs()
        .map(|dirs| dirs.data_local_dir().join("remote-access-manager.lock"))
        .unwrap_or_else(|_| std::env::temp_dir().join("remote-access-manager.lock"))
}

pub fn acquire() -> anyhow::Result<Option<SingleInstanceGuard>> {
    let path = lock_file_path();
    acquire_at(&path)
}

pub fn acquire_at(path: &Path) -> anyhow::Result<Option<SingleInstanceGuard>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| {
            format!(
                "Falha ao criar diretório da trava de instância única em {}",
                parent.display()
            )
        })?;
    }

    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .with_context(|| format!("Falha ao abrir arquivo de trava em {}", path.display()))?;

    match file.try_lock() {
        Ok(()) => {
            let _ = file.set_len(0);
            let _ = write!(file, "{}", std::process::id());
            let _ = file.flush();
            Ok(Some(SingleInstanceGuard { _file: file }))
        }
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(err)) => Err(err).with_context(|| {
            format!(
                "Falha ao adquirir trava de instância única em {}",
                path.display()
            )
        }),
    }
}

pub fn notify_already_running() {
    #[cfg(target_os = "windows")]
    {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title(ALERT_TITLE)
            .set_description(ALERT_MESSAGE)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }

    #[cfg(not(target_os = "windows"))]
    {
        tracing::warn!("{ALERT_MESSAGE}");
        if which::which("zenity").is_ok() {
            let _ = rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Warning)
                .set_title(ALERT_TITLE)
                .set_description(ALERT_MESSAGE)
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
        } else if which::which("kdialog").is_ok() {
            let _ = std::process::Command::new("kdialog")
                .args(["--title", ALERT_TITLE, "--sorry", ALERT_MESSAGE])
                .status();
        } else if which::which("notify-send").is_ok() {
            let _ = std::process::Command::new("notify-send")
                .args(["-u", "normal", "-i", "remote-access-manager", ALERT_TITLE, ALERT_MESSAGE])
                .status();
        } else {
            eprintln!("{ALERT_TITLE}: {ALERT_MESSAGE}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_blocks_second_acquire_until_dropped() {
        let dir = std::env::temp_dir().join(format!("rustrdm_lock_test_{}", uuid::Uuid::new_v4()));
        let lock_path = dir.join("remote-access-manager.lock");

        let guard1 = acquire_at(&lock_path)
            .expect("primeira aquisição não deve falhar")
            .expect("primeira instância deve obter a trava");

        let guard2 = acquire_at(&lock_path).expect("segunda tentativa não deve dar erro de IO");
        assert!(
            guard2.is_none(),
            "segunda instância deve ser bloqueada enquanto a primeira estiver ativa"
        );

        drop(guard1);

        let guard3 = acquire_at(&lock_path)
            .expect("terceira aquisição não deve falhar")
            .expect("após liberar a primeira trava, nova instância deve conseguir adquirir");
        drop(guard3);

        let _ = fs::remove_dir_all(&dir);
    }
}
