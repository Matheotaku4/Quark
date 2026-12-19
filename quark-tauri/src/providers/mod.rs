//! Boutiques, comptes et outils.
//!
//! Cette couche expose le cœur `quark::providers` à l'interface : synchronisation
//! des bibliothèques, connexion des comptes, installation/désinstallation et
//! adoption d'un jeu de boutique dans la bibliothèque Quark.

mod accounts;
mod adopt;
mod covers;
mod dto;
mod install;
mod install_info;
mod steam;
mod sync;
mod uninstall;

#[allow(unused_imports)]
pub use accounts::EpicOverlayDto;
pub use accounts::{
    epic_overlay_install, epic_overlay_status, provider_disconnect, provider_login,
    provider_save_credentials, provider_test_credentials, provider_tool_install,
};
pub use adopt::provider_adopt;
pub use covers::provider_ensure_covers;
pub use dto::providers_data;
#[allow(unused_imports)]
pub use dto::{
    AccountDto, ProviderCoverDto, ProviderGameDto, ProviderKeyDto, ProvidersDto, SteamImportReport,
    ToolDto,
};
pub use install::{provider_cancel, provider_install};
pub use install_info::{provider_check_updates, provider_install_info};
#[allow(unused_imports)]
pub use install_info::{ProviderInstallDlcDto, ProviderInstallInfoDto, ProviderUpdateDto};
pub use steam::{spawn_steam_auto_import, steam_import_installed};
pub use sync::provider_sync;
pub use uninstall::provider_uninstall;

// Macros générées par `#[tauri::command]` : `generate_handler!` les cherche dans
// le module `providers` sous le nom `__cmd__<commande>`.
#[doc(hidden)]
pub use accounts::{
    __cmd__epic_overlay_install, __cmd__epic_overlay_status, __cmd__provider_disconnect,
    __cmd__provider_login, __cmd__provider_save_credentials, __cmd__provider_test_credentials,
    __cmd__provider_tool_install,
};
#[doc(hidden)]
pub use accounts::{
    __tauri_command_name_epic_overlay_install, __tauri_command_name_epic_overlay_status,
    __tauri_command_name_provider_disconnect, __tauri_command_name_provider_login,
    __tauri_command_name_provider_save_credentials, __tauri_command_name_provider_test_credentials,
    __tauri_command_name_provider_tool_install,
};
#[doc(hidden)]
pub use adopt::__cmd__provider_adopt;
#[doc(hidden)]
pub use adopt::__tauri_command_name_provider_adopt;
#[doc(hidden)]
pub use covers::__cmd__provider_ensure_covers;
#[doc(hidden)]
pub use covers::__tauri_command_name_provider_ensure_covers;
#[doc(hidden)]
pub use dto::__cmd__providers_data;
#[doc(hidden)]
pub use dto::__tauri_command_name_providers_data;
#[doc(hidden)]
pub use install::{__cmd__provider_cancel, __cmd__provider_install};
#[doc(hidden)]
pub use install::{__tauri_command_name_provider_cancel, __tauri_command_name_provider_install};
#[doc(hidden)]
pub use install_info::{__cmd__provider_check_updates, __cmd__provider_install_info};
#[doc(hidden)]
pub use install_info::{
    __tauri_command_name_provider_check_updates, __tauri_command_name_provider_install_info,
};
#[doc(hidden)]
pub use steam::__cmd__steam_import_installed;
#[doc(hidden)]
pub use steam::__tauri_command_name_steam_import_installed;
#[doc(hidden)]
pub use sync::__cmd__provider_sync;
#[doc(hidden)]
pub use sync::__tauri_command_name_provider_sync;
#[doc(hidden)]
pub use uninstall::__cmd__provider_uninstall;
#[doc(hidden)]
pub use uninstall::__tauri_command_name_provider_uninstall;
