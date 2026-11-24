use crate::commands::error::{command_error, CommandResult};
use crate::shortcuts::{ShortcutBinding, ShortcutManager};
use tauri::{AppHandle, State};

#[tauri::command]
#[specta::specta]
pub fn get_registered_shortcuts(state: State<'_, ShortcutManager>) -> Vec<ShortcutBinding> {
    state.bindings()
}

/// Bind `id` to `accelerator` (`None` unbinds). Returns the updated bindings.
#[tauri::command]
#[specta::specta]
pub fn change_shortcut(
    app: AppHandle,
    state: State<'_, ShortcutManager>,
    id: String,
    accelerator: Option<String>,
) -> CommandResult<Vec<ShortcutBinding>> {
    apply(&app, &state, |m| m.change(&id, accelerator.as_deref()))
}

#[tauri::command]
#[specta::specta]
pub fn reset_shortcut(
    app: AppHandle,
    state: State<'_, ShortcutManager>,
    id: String,
) -> CommandResult<Vec<ShortcutBinding>> {
    apply(&app, &state, |m| m.reset(&id))
}

#[tauri::command]
#[specta::specta]
pub fn trigger_shortcut_action(app: AppHandle, id: String) -> CommandResult<()> {
    ShortcutManager::dispatch(&app, &id).map_err(command_error)
}

/// Mutate, rebuild the native menu so accelerators follow, and roll back on failure.
fn apply(
    app: &AppHandle,
    state: &ShortcutManager,
    mutate: impl FnOnce(&ShortcutManager) -> anyhow::Result<()>,
) -> CommandResult<Vec<ShortcutBinding>> {
    let before = state.snapshot();
    mutate(state).map_err(command_error)?;
    if let Err(error) = crate::app::rebuild_menu(app, state) {
        state.restore(before).map_err(command_error)?;
        return Err(command_error(error));
    }
    Ok(state.bindings())
}
