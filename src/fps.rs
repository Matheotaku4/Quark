//! Overlay FPS de Quark et moyenne des sessions.
//!
//! L'overlay est affiché par MangoHud (`MANGOHUD=1` + `MANGOHUD_CONFIG`) : un
//! petit compteur de FPS, de la taille de celui de Steam par défaut, activé par
//! défaut et basculé par F8. MangoHud journalise aussi la session
//! dans un dossier propre au jeu ; à la fin de la partie, Quark calcule la
//! moyenne des FPS et supprime les journaux bruts.

use crate::config::{FpsOverlayOptions, data_dir};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Nombre de lignes maximales lues dans un journal : au-delà, le reste est
/// ignoré pour qu'un fichier anormal ne bloque jamais la fin de partie.
const MAX_LOG_LINES: usize = 2_000_000;
/// Cadence de journalisation MangoHud, en millisecondes.
const LOG_INTERVAL_MS: u32 = 1000;
/// Moyenne maximale plausible, en FPS : une valeur au-delà est ignorée.
const MAX_AVERAGE_FPS: f64 = 10_000.0;

/// Dossier des journaux FPS d'un jeu. Un seul dossier par jeu : Quark
/// n'autorise qu'une session à la fois pour un même jeu.
pub fn log_dir(game_id: &str) -> PathBuf {
    data_dir().join("fps-logs").join(safe_id(game_id))
}

fn safe_id(game_id: &str) -> String {
    let mut out = String::new();
    for ch in game_id.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches(|ch| ch == '-' || ch == '.');
    if trimmed.is_empty() {
        "jeu".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Chemin transmissible à MangoHud (`MANGOHUD_CONFIG` est séparé par des
/// virgules). Un chemin avec une virgule ou non UTF-8 désactive seulement le
/// journal, pas l'overlay.
fn output_folder(dir: &Path) -> Option<&str> {
    let text = dir.to_str()?;
    if text.is_empty() || text.contains([',', '\n', '\r']) {
        None
    } else {
        Some(text)
    }
}

/// Clés de journalisation pour une session : dossier de sortie, démarrage
/// automatique et une mesure par seconde.
pub fn log_keys(dir: &Path) -> Option<String> {
    let folder = output_folder(dir)?;
    Some(format!(
        "output_folder={folder},autostart_log=1,log_interval={LOG_INTERVAL_MS}"
    ))
}

/// Clés de journalisation d'un jeu, quand le dossier est utilisable.
pub fn log_keys_for_game(game_id: &str) -> Option<String> {
    log_keys(&log_dir(game_id))
}

/// Prépare un dossier de journal vide pour une nouvelle session. Un ancien
/// dossier (session interrompue) est effacé : il ne doit pas fausser la
/// moyenne de la session qui commence.
pub fn prepare_log_dir(game_id: &str) -> Option<PathBuf> {
    let dir = log_dir(game_id);
    output_folder(&dir)?;
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// Configuration MangoHud de l'overlay FPS, avec journalisation quand le
/// dossier est utilisable.
pub fn overlay_config(options: &FpsOverlayOptions, game_id: &str) -> String {
    match log_keys_for_game(game_id) {
        Some(keys) => format!("{},{}", options.mangohud_config(), keys),
        None => options.mangohud_config(),
    }
}

/// Ajoute les clés de journalisation à une configuration MangoHud existante
/// (options propres au jeu). Le HUD du jeu garde la main sur l'affichage.
pub fn append_logging(config: &str, game_id: &str) -> Option<String> {
    let keys = log_keys_for_game(game_id)?;
    let base = config.trim().trim_matches(',');
    Some(if base.is_empty() {
        keys
    } else {
        format!("{base},{keys}")
    })
}

/// Moyenne des FPS lue dans un journal MangoHud. Le fichier commence par un
/// préambule système puis une ligne d'en-tête `fps,frametime,…` ; la moyenne
/// est `1000 / moyenne(frametime)`, comme le résumé de MangoHud.
fn parse_main_log(path: &Path) -> Option<(usize, f64)> {
    let file = std::fs::File::open(path).ok()?;
    let reader = BufReader::with_capacity(64 * 1024, file);
    let mut header = false;
    let mut rows = 0usize;
    let mut total_ms = 0.0f64;
    for (index, line) in reader.lines().enumerate() {
        if index >= MAX_LOG_LINES {
            break;
        }
        let Ok(line) = line else {
            continue;
        };
        let line = line.trim();
        if !header {
            if line.starts_with("fps,frametime") {
                header = true;
            }
            continue;
        }
        if line.is_empty() {
            continue;
        }
        let mut columns = line.split(',');
        let _fps = columns.next();
        let Some(ms) = columns
            .next()
            .and_then(|value| value.trim().parse::<f64>().ok())
        else {
            continue;
        };
        if ms.is_finite() && ms > 0.0 && ms < 60_000.0 {
            total_ms += ms;
            rows += 1;
        }
    }
    (rows > 0).then(|| {
        let average = 1000.0 / (total_ms / rows as f64);
        (rows, average)
    })
}

/// Repli sur le résumé MangoHud (`*_summary.csv`) quand le journal principal
/// manque : la colonne `Average FPS` est lue d'après l'en-tête.
fn parse_summary_log(path: &Path) -> Option<f64> {
    let file = std::fs::File::open(path).ok()?;
    let reader = BufReader::with_capacity(16 * 1024, file);
    let mut column: Option<usize> = None;
    for line in reader.lines().map_while(Result::ok).take(MAX_LOG_LINES) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let cells: Vec<&str> = line.split(',').map(str::trim).collect();
        if let Some(index) = column {
            if let Some(value) = cells.get(index).and_then(|value| value.parse::<f64>().ok())
                && value.is_finite()
                && value > 0.0
            {
                return Some(value);
            }
            column = None;
        } else if let Some(index) = cells.iter().position(|cell| *cell == "Average FPS") {
            column = Some(index);
        }
    }
    None
}

/// Moyenne des FPS des journaux d'un dossier. Le fichier principal le plus
/// fourni gagne (les lanceurs secondaires journalisent aussi) ; le résumé
/// MangoHud sert de repli si aucun journal principal exploitable n'existe.
pub fn average_from_dir(dir: &Path) -> Option<f32> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
        })
        .collect();
    paths.sort();
    let mut best: Option<(usize, f64)> = None;
    let mut summaries: Vec<PathBuf> = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if name.ends_with("_summary.csv") {
            summaries.push(path);
            continue;
        }
        if let Some((rows, average)) = parse_main_log(&path)
            && best.as_ref().is_none_or(|(best_rows, _)| rows > *best_rows)
        {
            best = Some((rows, average));
        }
    }
    let average = match best {
        Some((_, average)) => average,
        None => summaries.iter().find_map(|path| parse_summary_log(path))?,
    };
    if average.is_finite() && average > 0.0 && average <= MAX_AVERAGE_FPS {
        Some(((average * 10.0).round() / 10.0) as f32)
    } else {
        None
    }
}

fn finish_dir(dir: &Path) -> Option<f32> {
    let average = average_from_dir(dir);
    let _ = std::fs::remove_dir_all(dir);
    average
}

/// Termine la session : calcule la moyenne des FPS puis supprime les journaux
/// bruts. Retourne `None` quand aucun relevé exploitable n'existe.
pub fn finish_session(game_id: &str) -> Option<f32> {
    finish_dir(&log_dir(game_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn dossier(nom: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "quark-fps-{nom}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn l_overlay_par_defaut_est_un_petit_compteur_fps_bascule_par_f8() {
        let options = FpsOverlayOptions::default();
        assert!(options.enabled);
        assert_eq!(options.font_size, 16, "taille du compteur Steam");
        let config = options.mangohud_config();
        assert!(config.starts_with("fps,"), "{config}");
        assert!(!config.contains("fps_only"), "{config}");
        assert!(config.contains("position=top-left"), "{config}");
        assert!(config.contains("table_columns=1"), "{config}");
        assert!(config.contains("width=16384"), "{config}");
        assert!(config.contains("offset_x=15"), "{config}");
        assert!(config.contains("font_size=16"), "{config}");
        assert!(config.contains("text_color=00FF00"), "{config}");
        assert!(config.contains("engine_color=00FF00"), "{config}");
        assert!(config.contains("background_alpha=0.00"), "{config}");
        assert!(config.contains("frametime=0"), "{config}");
        assert!(config.contains("hud_compact=1"), "{config}");
        assert!(config.contains("fps_text=\u{a0}"), "{config}");
        assert!(config.contains("hide_fps_superscript=1"), "{config}");
        assert!(config.contains("toggle_hud=F8"), "{config}");
        assert!(!config.contains("gpu_stats"), "{config}");
        assert!(!config.contains("cpu_stats"), "{config}");
    }

    #[test]
    fn les_positions_placent_le_compteur_et_le_point_hors_ecran() {
        let mut options = FpsOverlayOptions {
            font_size: 72,
            position: "top-right".to_string(),
            ..FpsOverlayOptions::default()
        };
        let config = options.mangohud_config();
        assert!(config.contains("position=top-right"), "{config}");
        assert!(config.contains("table_columns=1"), "{config}");
        assert!(config.contains("offset_x=16221"), "{config}");

        for position in ["top-center", "bottom-center"] {
            options.position = position.to_string();
            let config = options.mangohud_config();
            assert!(config.contains(&format!("position={position}")), "{config}");
            assert!(config.contains("table_columns=2"), "{config}");
            assert!(config.contains("offset_x=0"), "{config}");
        }

        options.font_size = 16;
        options.position = "middle-right".to_string();
        let config = options.mangohud_config();
        assert!(config.contains("offset_x=16333"), "{config}");
    }

    #[test]
    fn les_reglages_invalides_retombent_sur_des_valeurs_sures() {
        let options = FpsOverlayOptions {
            enabled: true,
            toggle_key: "Shift_L+F8".to_string(),
            position: "bottom-right".to_string(),
            font_size: 200,
            color: "#ff8800".to_string(),
        };
        let config = options.mangohud_config();
        assert!(config.contains("position=bottom-right"), "{config}");
        assert!(config.contains("font_size=72"), "{config}");
        assert!(config.contains("offset_x=16221"), "{config}");
        assert!(config.contains("text_color=FF8800"), "{config}");
        assert!(config.contains("engine_color=FF8800"), "{config}");
        assert!(config.contains("background_alpha=0.00"), "{config}");
        assert!(config.contains("toggle_hud=Shift_L+F8"), "{config}");

        let bad = FpsOverlayOptions {
            enabled: true,
            toggle_key: "F8,log_duration=1".to_string(),
            position: "ailleurs".to_string(),
            font_size: 0,
            color: "vert".to_string(),
        };
        let config = bad.mangohud_config();
        assert!(config.contains("position=top-left"), "{config}");
        assert!(config.contains("font_size=8"), "{config}");
        assert!(config.contains("offset_x=15"), "{config}");
        assert!(config.contains("text_color=00FF00"), "{config}");
        assert!(config.contains("toggle_hud=F8"), "{config}");
        assert!(!config.contains("log_duration"), "{config}");
    }

    #[test]
    fn le_journal_est_ajoute_a_la_configuration_sans_doubler_les_virgules() {
        let dir = dossier("config");
        let keys = log_keys(&dir).unwrap();
        assert!(keys.contains("autostart_log=1"), "{keys}");
        assert!(keys.contains("log_interval=1000"), "{keys}");
        assert!(keys.contains(&format!("output_folder={}", dir.display())));
        assert_eq!(
            append_logging("", "jeu"),
            Some(format!(
                "output_folder={},autostart_log=1,log_interval=1000",
                log_dir("jeu").display()
            ))
        );
        let merged = append_logging("fps,gpu_stats,", "jeu").unwrap();
        assert!(
            merged.starts_with("fps,gpu_stats,output_folder="),
            "{merged}"
        );
        assert!(!merged.contains(",,"), "{merged}");
        let comma = PathBuf::from("/tmp/a,b");
        assert!(log_keys(&comma).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn la_moyenne_utilise_le_journal_principal_le_plus_fourni() {
        let dir = dossier("moyenne");
        std::fs::write(
            dir.join("jeu_2026-12-23_10-00-00.csv"),
            "os,cpu,gpu\nLinux,CPU,GPU\nfps,frametime,cpu_load\n60,16.67,1\n30,33.33,1\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("lanceur_2026-12-23_10-00-00.csv"),
            "fps,frametime\n240,4.16\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("jeu_2026-12-23_10-00-00_summary.csv"),
            "0.1% Min FPS,1% Min FPS,97% Percentile FPS,Average FPS\n10,20,50,99.0\n",
        )
        .unwrap();
        let average = average_from_dir(&dir).expect("moyenne");
        assert!((average - 40.0).abs() < 0.01, "{average}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn le_resume_sert_de_repli_et_les_lignes_invalides_sont_ignorees() {
        let dir = dossier("resume");
        std::fs::write(
            dir.join("jeu_2026-12-23_10-00-00.csv"),
            "fps,frametime\n0,0\nnan,nan\n30,-1\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("jeu_2026-12-23_10-00-00_summary.csv"),
            "0.1% Min FPS,1% Min FPS,97% Percentile FPS,Average FPS,GPU Load\n10,20,50,55.5,40\n",
        )
        .unwrap();
        let average = average_from_dir(&dir).expect("moyenne du résumé");
        assert!((average - 55.5).abs() < 0.01, "{average}");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(average_from_dir(&dir).is_none());
    }

    #[test]
    fn la_fin_de_session_supprime_les_journaux_bruts() {
        let dir = dossier("fin");
        std::fs::write(dir.join("jeu.csv"), "fps,frametime\n120,8.0\n120,8.0\n").unwrap();
        let average = finish_dir(&dir).expect("moyenne");
        assert!((average - 125.0).abs() < 0.01, "{average}");
        assert!(!dir.exists(), "les journaux bruts doivent être supprimés");
    }

    #[test]
    fn la_moyenne_du_jeu_est_ponderee_par_la_duree_des_sessions() {
        use crate::config::{Game, PlaySession};
        let mut game = Game::default();
        game.record_session_with_fps(100, 100, Some(60.0));
        game.record_session_with_fps(300, 300, Some(30.0));
        game.record_session_with_fps(600, 100, None);
        assert_eq!(game.average_fps(), Some(37.5));
        // Point de contrôle intermédiaire : la durée change, la moyenne connue reste.
        game.record_session(100, 200);
        assert_eq!(game.sessions[0].fps_avg, Some(60.0));
        assert_eq!(game.average_fps(), Some(42.0));

        let old: PlaySession = serde_json::from_str(r#"{"start":1,"secs":2}"#).unwrap();
        assert_eq!(old.fps_avg, None);
        assert!(!serde_json::to_string(&old).unwrap().contains("fps_avg"));
        let with = PlaySession {
            start: 1,
            secs: 2,
            fps_avg: Some(59.9),
        };
        assert!(serde_json::to_string(&with).unwrap().contains("fps_avg"));
        assert_eq!(Game::default().average_fps(), None);

        // Une durée extrême venue d'un profil importé ne déborde pas.
        let huge = Game {
            sessions: vec![
                PlaySession {
                    start: 1,
                    secs: u64::MAX,
                    fps_avg: Some(60.0),
                },
                PlaySession {
                    start: 2,
                    secs: u64::MAX,
                    fps_avg: Some(30.0),
                },
            ],
            ..Game::default()
        };
        let average = huge.average_fps().expect("moyenne");
        assert!(average.is_finite() && average > 0.0, "{average}");
    }

    #[test]
    fn la_configuration_fps_overlay_se_charge_avec_des_valeurs_sures() {
        let settings: crate::config::Settings =
            serde_json::from_str(r#"{"fps_overlay":{"enabled":false,"font_size":99}}"#).unwrap();
        assert!(!settings.fps_overlay.enabled);
        assert_eq!(settings.fps_overlay.toggle_key(), "F8");
        assert_eq!(settings.fps_overlay.position(), "top-left");
        assert_eq!(settings.fps_overlay.font_size(), 72);
        assert_eq!(settings.fps_overlay.color(), "00FF00");
        let missing: crate::config::Settings = serde_json::from_str("{}").unwrap();
        assert!(missing.fps_overlay.enabled);
        assert_eq!(missing.fps_overlay.font_size, 16);
    }

    #[test]
    fn l_identifiant_de_dossier_est_assaini() {
        assert_eq!(safe_id("../Hades/../x"), "Hades-..-x");
        assert_eq!(safe_id(".."), "jeu");
        assert_eq!(safe_id("g-1"), "g-1");
    }
}
