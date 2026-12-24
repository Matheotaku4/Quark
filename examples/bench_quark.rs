//! Benchmarks reproductibles des chemins coûteux de Quark.
//!
//! Usage : `cargo run --release --locked --example bench_quark`
//! Variable facultative : `QUARK_BENCH_ITERATIONS` (défaut : 5).
//!
//! Les données sont synthétiques et déterministes ; aucun seuil n'est imposé.
//! Chaque mesure est le temps médian d'une opération complète, précédé d'un
//! échauffement.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use quark::config::{Game, GameStatus, HomeSort, Library, LibrarySort, PlaySession, Settings};
use quark::providers::cloud_saves;
use quark::unpack;

struct Case {
    name: &'static str,
    unit: &'static str,
    samples_ms: Vec<f64>,
}

fn median(samples: &[f64]) -> f64 {
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    }
}

fn measure<F: FnMut() -> Result<(), String>>(
    name: &'static str,
    unit: &'static str,
    iterations: usize,
    mut run: F,
) -> Case {
    // Échauffement : caches de fichiers et allocations initiales.
    if let Err(error) = run() {
        eprintln!("échec de l'échauffement pour {name} : {error}");
    }
    let mut samples_ms = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let started = Instant::now();
        if let Err(error) = run() {
            eprintln!("échec de mesure pour {name} : {error}");
        }
        samples_ms.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    Case {
        name,
        unit,
        samples_ms,
    }
}

fn make_library(count: usize) -> Library {
    let settings = Settings {
        schema_version: 2,
        onboarding_done: true,
        screenshots_tab_added: true,
        defaults_migrated: true,
        prefix_defaults_migrated: true,
        extension_defaults_cleared: true,
        ..Settings::default()
    };
    let mut library = Library {
        settings,
        ..Library::default()
    };
    let genres = [
        "Action",
        "RPG",
        "Aventure",
        "Stratégie",
        "Course",
        "Puzzle",
        "Simulation",
        "Horreur",
    ];
    let tags = [
        "coop",
        "solo",
        "difficile",
        "histoire",
        "rapide",
        "monde ouvert",
        "roguelike",
        "détente",
    ];
    let mut seed = 0x5eed_1234u64;
    let mut next = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    for index in 0..count {
        let name = format!(
            "Jeu de test {index} : {}",
            [
                "Les Ombres",
                "Course Infinie",
                "Royaume",
                "Nuit Blanche",
                "Échos"
            ][index % 5]
        );
        let mut game = Game::new(&name, format!("/tmp/quark-bench/jeu-{index}/jeu.exe"));
        game.id = format!("jeu-{index:05}");
        game.developer = format!("Studio {}", index % 137);
        game.released = format!(
            "{}-{:02}-{:02}",
            2000 + index % 25,
            1 + index % 12,
            1 + index % 28
        );
        game.genres = vec![
            genres[index % genres.len()].to_string(),
            genres[next() % genres.len()].to_string(),
        ];
        game.tags = vec![
            tags[index % tags.len()].to_string(),
            tags[next() % tags.len()].to_string(),
        ];
        game.playtime_secs = (index as u64 * 137) % 40_000;
        game.favorite = index % 11 == 0;
        game.status = GameStatus::ALL[index % GameStatus::ALL.len()];
        game.added_at = 1_600_000_000 + (index as i64) * 37;
        let session_count = index % 8;
        game.sessions = (0..session_count)
            .map(|offset| PlaySession {
                start: 1_700_000_000 + index as i64 * 60 + offset as i64 * 3600,
                secs: 600 + ((index * 53 + offset * 97) % 7200) as u64,
                fps_avg: None,
            })
            .collect();
        if let Some(last) = game.sessions.last() {
            game.last_played = Some(last.start);
        }
        library.games.push(game);
    }
    library
}

fn make_save_folder(root: &Path, files: usize, size: usize) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|error| error.to_string())?;
    for index in 0..files {
        let sub = root.join(format!("slot-{}", index % 7));
        std::fs::create_dir_all(&sub).map_err(|error| error.to_string())?;
        let mut content = vec![0u8; size];
        let fill = ((index * 31) % 251) as u8;
        content.fill(fill);
        content[..8.min(size)].copy_from_slice(&(index as u64).to_le_bytes()[..8.min(size)]);
        std::fs::write(sub.join(format!("save-{index:04}.dat")), content)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn make_tar_gz(path: &Path, files: usize, size: usize) -> Result<(), String> {
    let mut tar_bytes = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_bytes);
        for index in 0..files {
            let mut content = vec![b'a' + (index % 26) as u8; size];
            content[..8.min(size)].copy_from_slice(&(index as u64).to_le_bytes()[..8.min(size)]);
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(
                    &mut header,
                    format!("mod-{}/data/file-{index:03}.txt", index % 5),
                    &content[..],
                )
                .map_err(|error| error.to_string())?;
        }
        builder.finish().map_err(|error| error.to_string())?;
    }
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder
        .write_all(&tar_bytes)
        .map_err(|error| error.to_string())?;
    let compressed = encoder.finish().map_err(|error| error.to_string())?;
    std::fs::write(path, compressed).map_err(|error| error.to_string())
}

fn synthetic_achievements_ini(rows: usize) -> String {
    let mut text = String::new();
    for index in 0..rows {
        text.push_str(&format!("[ACH_{index:04}]\n"));
        text.push_str(&format!("Name=Succès de test {index}\n"));
        text.push_str(&format!(
            "Desc=Terminer l'étape {index} avec au moins {} étoiles.\n",
            index % 3 + 1
        ));
        text.push_str(if index % 3 == 0 {
            "Unlocked=1\n"
        } else {
            "Unlocked=0\n"
        });
        text.push_str(&format!("CurProgress={}\n", index % 10));
        text.push_str("MaxProgress=10\n\n");
    }
    text
}

fn main() {
    let iterations = std::env::var("QUARK_BENCH_ITERATIONS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(5);
    let base: PathBuf = std::env::temp_dir().join(format!(
        "quark-bench-{}-{}",
        std::process::id(),
        quark::config::new_id()
    ));
    let config_dir = base.join("config");
    let data_dir = base.join("data");
    std::fs::create_dir_all(&config_dir).expect("dossier de configuration");
    std::fs::create_dir_all(&data_dir).expect("dossier de données");
    // Sécurité : l'exemple est mono-thread et définit son isolement avant de
    // lancer la moindre bibliothèque ou tâche.
    unsafe {
        std::env::set_var("QUARK_CONFIG_DIR", &config_dir);
        std::env::set_var("QUARK_DATA_DIR", &data_dir);
    }

    let game_count = 2_000usize;
    let mut library = make_library(game_count);
    if let Err(error) = library.save() {
        eprintln!("échec de préparation de la bibliothèque : {error}");
        std::process::exit(1);
    }
    let serialized = serde_json::to_string_pretty(&library).expect("sérialisation");
    let serialized_bytes = serialized.len() as f64 / (1024.0 * 1024.0);
    println!(
        "Quark benchmarks — {game_count} jeux, {} itérations, config {:.2} Mio",
        iterations, serialized_bytes
    );
    let mut cases = Vec::new();

    cases.push(measure(
        "bibliothèque — chargement (JSON + migrations)",
        "opération",
        iterations,
        || {
            let loaded = Library::load();
            if loaded.load_error.is_some() || loaded.games.len() != game_count {
                return Err(format!("chargement incomplet : {:?}", loaded.load_error));
            }
            Ok(())
        },
    ));

    let queries = [
        "jeu",
        "test",
        "course",
        "royaume",
        "nuit blanche",
        "studio 42",
        "coop",
        "difficile",
        "échos",
        "inexistant",
    ];
    cases.push(measure(
        "recherche — 10 requêtes × 2000 jeux",
        "lot de 10 requêtes",
        iterations,
        || {
            let mut matches = 0usize;
            for _ in 0..20 {
                for query in queries {
                    matches += library
                        .games
                        .iter()
                        .filter(|game| game.matches_query(query))
                        .count();
                }
            }
            if matches == 0 {
                return Err("aucun résultat de recherche".to_string());
            }
            Ok(())
        },
    ));
    cases.push(measure(
        "tri et filtrage — liste complète + accueil",
        "opération",
        iterations,
        || {
            let ids = library.sorted_ids_by(LibrarySort::Playtime);
            let _ = library.sorted_ids();
            let _ = library.filtered_ids(HomeSort::Recent);
            if ids.len() != game_count {
                return Err("tri incomplet".to_string());
            }
            Ok(())
        },
    ));

    cases.push(measure(
        "sérialisation — écriture + relecture JSON typée",
        "opération",
        iterations,
        || {
            let text = serde_json::to_vec_pretty(&library).map_err(|error| error.to_string())?;
            let decoded: Library =
                serde_json::from_slice(&text).map_err(|error| error.to_string())?;
            if decoded.games.len() != game_count {
                return Err("relecture incomplète".to_string());
            }
            Ok(())
        },
    ));
    cases.push(measure(
        "persistance — sauvegarde atomique (fsync + renommage)",
        "opération",
        iterations,
        || library.save(),
    ));

    let save_dir = base.join("saves/jeu-bench");
    make_save_folder(&save_dir, 300, 2048).expect("dossier de sauvegarde de test");
    cases.push(measure(
        "instantanés — création (300 fichiers, 600 Kio)",
        "opération",
        iterations,
        || {
            cloud_saves::snapshot_save_folder(&save_dir, "jeu-bench").map(|_| ())?;
            Ok(())
        },
    ));
    // Trois instantanés supplémentaires pour que la validation compare
    // réellement plusieurs empreintes stockées au contenu.
    for _ in 0..3 {
        let _ = cloud_saves::snapshot_save_folder(&save_dir, "jeu-bench");
    }
    let snapshot_count = cloud_saves::list_snapshots("jeu-bench").len();
    cases.push(measure(
        "comparaison de sauvegardes — validation des instantanés",
        "opération",
        iterations,
        || {
            let listed = cloud_saves::list_snapshots("jeu-bench");
            if listed.is_empty() || snapshot_count == 0 {
                return Err("instantanés non listés".to_string());
            }
            Ok(())
        },
    ));
    cases.push(measure(
        "empreinte de sauvegarde — 300 fichiers, 600 Kio",
        "opération",
        iterations,
        || {
            let (files, bytes, digest) = cloud_saves::snapshot_digest_of(&save_dir)?;
            if files != 300 || bytes == 0 || digest.len() != 64 {
                return Err("empreinte incohérente".to_string());
            }
            Ok(())
        },
    ));

    let archive = base.join("bench.tar.gz");
    make_tar_gz(&archive, 200, 4096).expect("archive de test");
    let archive_kib = std::fs::metadata(&archive)
        .map(|meta| meta.len() as f64 / 1024.0)
        .unwrap_or(0.0);
    let mut unpack_counter = 0usize;
    cases.push(measure(
        "extraction — tar.gz (200 fichiers, 800 Kio, 5 dossiers)",
        "opération",
        iterations,
        || {
            unpack_counter += 1;
            let dest = base.join(format!("extract-{unpack_counter}"));
            unpack::unpack(&archive, &dest)?;
            let count = std::fs::read_dir(&dest)
                .map_err(|error| error.to_string())?
                .flatten()
                .count();
            if count != 5 {
                return Err(format!("extraction incomplète : {count} dossiers"));
            }
            Ok(())
        },
    ));
    println!("archive tar.gz : {archive_kib:.1} Kio");

    let achievements = synthetic_achievements_ini(500);
    cases.push(measure(
        "métadonnées — parseur de succès locales (500 entrées)",
        "opération",
        iterations,
        || {
            let info = quark::achievements_file::parse(&achievements, Path::new("/tmp"));
            if info.rows.len() != 500 {
                return Err("succès non analysés".to_string());
            }
            Ok(())
        },
    ));

    println!();
    for case in &cases {
        let med = median(&case.samples_ms);
        let min = case
            .samples_ms
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min);
        let max = case
            .samples_ms
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        println!(
            "{:<62} médiane {:9.3} ms  (min {:9.3}, max {:9.3}) — {}",
            case.name, med, min, max, case.unit
        );
    }
    let _ = std::fs::remove_dir_all(&base);
}
