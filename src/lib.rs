//! Cœur métier de Quark, consommé par l'application native `quark`.
//!
//! Ce fichier n'expose que la logique non graphique : configuration, boutiques,
//! Proton, sessions et sauvegardes.

pub mod achievements_bridge;
pub mod achievements_file;
pub mod archive;
pub mod artwork;
pub mod backups;
pub mod coach;
pub mod collections;
pub mod config;
pub mod diagnostics;
pub mod disk;
pub mod download_queue;
pub mod extensions;
pub mod fps;
pub mod game_search;
pub mod gog_saves;
pub mod howlongtobeat;
pub mod i18n;
pub mod igdb;
pub mod installer;
pub mod ludusavi;
pub mod maintenance;
pub mod media;
pub mod metadata;
pub mod mods;
pub mod net;
pub mod news;
pub mod process;
pub mod profile;
pub mod proton;
pub mod proton_manager;
pub mod protondb;
pub mod providers;
pub mod rawg;
pub mod reco;
pub mod recomp;
pub mod scan;
pub mod session;
pub mod stats;
pub mod steam_store;
pub mod steamlib;
pub mod sysdeps;
pub mod unpack;
pub mod update;
pub mod winetricks;

/// Pont minimal pour les cibles `cargo-fuzz` (IRD-201). Les fonctions sont
/// stables et ne servent qu'à exercer les parseurs d'entrées non fiables.
#[doc(hidden)]
pub mod fuzz_bridge {
    pub fn artwork(bytes: &[u8]) {
        let _ = crate::artwork::image_size(bytes);
        let _ = crate::artwork::dimensions(bytes);
    }

    pub fn archive_tar(bytes: &[u8]) {
        let _ = crate::archive::extract_member(bytes, "entry");
    }

    pub fn update_elf(bytes: &[u8]) {
        let _ = crate::update::verify_elf_x86_64(bytes);
    }

    pub fn safe_relative(bytes: &[u8]) {
        let text = String::from_utf8_lossy(bytes);
        let _ = crate::unpack::safe_relative(std::path::Path::new(text.as_ref()));
    }
}
