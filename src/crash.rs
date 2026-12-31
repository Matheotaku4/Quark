//! Crash Doctor : capture et analyse locale des fins de session anormales.
//!
//! Quand un jeu lancé par Quark se termine anormalement (code de sortie non
//! nul, signal) ou trop vite, le journal de session est analysé par une base
//! de recettes versionnée dans le dépôt (`crash_recipes.json`). Chaque
//! diagnostic cite la ligne du journal qui le justifie, donne un niveau de
//! confiance et propose des correctifs que l'utilisateur confirme avant
//! application. Chaque correctif laisse une trace annulable dans l'historique
//! du jeu.
//!
//! Tout se passe hors ligne : aucun journal n'est envoyé.

use crate::config::{self, Game, Library, ProtonMode, Settings};
use crate::proton::ProtonRuntime;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Base de recettes embarquée, versionnée avec le code.
pub const RECIPES_JSON: &str = include_str!("crash_recipes.json");
/// Durée en dessous de laquelle une session est considérée comme trop courte
/// pour être un vrai jeu (lancement raté, fermeture immédiate).
pub const FAST_EXIT_SECS: u64 = 60;
/// Nombre d'entrées conservées par jeu dans l'historique.
pub const MAX_HISTORY_ENTRIES: usize = 50;
/// Nombre de correctifs conservés par jeu.
pub const MAX_FIXES: usize = 50;
/// Longueur maximale de l'extrait de journal conservé.
pub const EXCERPT_MAX_CHARS: usize = 240;
/// Octets lus au plus dans le journal (la fin du fichier).
pub const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;
/// Taille maximale lue pour l'historique Crash Doctor d'un jeu.
pub const MAX_HISTORY_BYTES: u64 = 4 * 1024 * 1024;

const CATEGORIES: [&str; 8] = [
    "dll",
    "runtime",
    "graphics",
    "anticheat",
    "media",
    "path",
    "prefix",
    "unknown",
];
const FIX_KINDS: [&str; 6] = [
    "winetricks",
    "dll_override",
    "change_proton",
    "set_env",
    "repair_prefix",
    "recreate_prefix",
];
const REGISTRY_FILES: [&str; 3] = ["system.reg", "user.reg", "userdef.reg"];

// ---------------------------------------------------------------------------
// Recettes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

impl Confidence {
    pub fn key(self) -> &'static str {
        match self {
            Confidence::Low => "low",
            Confidence::Medium => "medium",
            Confidence::High => "high",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "low" => Some(Confidence::Low),
            "medium" => Some(Confidence::Medium),
            "high" => Some(Confidence::High),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct Recipe {
    id: String,
    category: String,
    confidence: Confidence,
    patterns: Vec<String>,
    #[serde(default)]
    fixes: Vec<String>,
    #[serde(default)]
    advice: Vec<String>,
}

struct CompiledPattern {
    regex: regex::Regex,
}

struct CompiledRecipe {
    recipe: Recipe,
    patterns: Vec<CompiledPattern>,
}

struct RecipeDb {
    version: u32,
    recipes: Vec<CompiledRecipe>,
}

impl RecipeDb {
    fn parse(json: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            version: u32,
            recipes: Vec<Recipe>,
        }
        let raw: Raw = serde_json::from_str(json).map_err(|error| error.to_string())?;
        if raw.version == 0 {
            return Err("version de recettes absente".to_string());
        }
        let mut recipes = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for recipe in raw.recipes {
            if recipe.id.trim().is_empty() || seen.contains(&recipe.id) {
                return Err(format!(
                    "identifiant de recette invalide ou en double : {}",
                    recipe.id
                ));
            }
            if !CATEGORIES.contains(&recipe.category.as_str()) {
                return Err(format!(
                    "catégorie inconnue pour {} : {}",
                    recipe.id, recipe.category
                ));
            }
            if recipe.patterns.is_empty() {
                return Err(format!("recette sans motif : {}", recipe.id));
            }
            for kind in &recipe.fixes {
                if !FIX_KINDS.contains(&kind.as_str()) {
                    return Err(format!("correctif inconnu pour {} : {kind}", recipe.id));
                }
            }
            for advice in &recipe.advice {
                if advice.trim().is_empty() {
                    return Err(format!("conseil vide pour {}", recipe.id));
                }
            }
            let mut patterns = Vec::new();
            for pattern in &recipe.patterns {
                let regex = RegexBuilder::new(pattern)
                    .case_insensitive(true)
                    .size_limit(1 << 20)
                    .build()
                    .map_err(|error| format!("motif invalide pour {} : {error}", recipe.id))?;
                patterns.push(CompiledPattern { regex });
            }
            seen.push(recipe.id.clone());
            recipes.push(CompiledRecipe { recipe, patterns });
        }
        Ok(Self {
            version: raw.version,
            recipes,
        })
    }
}

fn recipe_db() -> &'static RecipeDb {
    static DB: OnceLock<RecipeDb> = OnceLock::new();
    DB.get_or_init(|| RecipeDb::parse(RECIPES_JSON).expect("base de recettes de crash invalide"))
}

/// Version de la base de recettes embarquée.
pub fn recipes_version() -> u32 {
    recipe_db().version
}

// ---------------------------------------------------------------------------
// Diagnostic et correctifs proposés
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Diagnosis {
    /// Identifiant de recette, ou `unknown` si aucun motif ne correspond.
    pub recipe_id: String,
    pub category: String,
    pub confidence: Confidence,
    /// Ligne du journal qui justifie le diagnostic, expurgée et bornée.
    pub excerpt: String,
    /// Numéro de ligne (1 = première ligne du journal), 0 si inconnu.
    pub line_number: usize,
    /// DLL citée dans le journal, si un nom a pu être extrait.
    pub dll: Option<String>,
    /// Clés de conseils à traduire (`crash.advice.<clé>`).
    pub advice: Vec<String>,
    /// Version de la base de recettes utilisée.
    pub recipe_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FixAction {
    Winetricks { verbs: Vec<String> },
    DllOverride { dll: String },
    ChangeProton { runtime: Option<String> },
    SetEnv { name: String, value: String },
    RepairPrefix,
    RecreatePrefix,
}

/// Correctif concret proposé pour un diagnostic. Rien n'est appliqué sans
/// confirmation de l'utilisateur.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FixProposal {
    pub id: String,
    pub action: FixAction,
    /// Vrai si le correctif remplace ou retire des données (préfixe recréé) :
    /// l'interface l'annonce clairement avant confirmation.
    pub destructive: bool,
}

/// Contexte d'erreur exigé pour les motifs à confiance « high » : une simple
/// mention de DLL ou de nom d'anti-triche dans un journal normal ne suffit pas.
fn error_context(line: &str) -> bool {
    const KEYWORDS: [&str; 16] = [
        "err:",
        "error",
        "fail",
        "fatal",
        "exception",
        "crash",
        "abort",
        "not found",
        "missing",
        "denied",
        "cannot",
        "could not",
        "unable",
        "unsupported",
        "not supported",
        "invalid",
    ];
    let lower = line.to_ascii_lowercase();
    KEYWORDS.iter().any(|keyword| lower.contains(keyword))
        || lower.contains("corrupt")
        || lower.contains("no space")
        || lower.contains("permission")
        || lower.contains("refused")
}

/// Analyse un journal hors ligne. `prefix_broken` signale un préfixe Proton
/// présent mais privé de `drive_c` (contrôle structurel, sans le journal).
pub fn analyze(log: &str, prefix_broken: bool) -> Diagnosis {
    let db = recipe_db();
    let lines: Vec<&str> = log.lines().collect();
    // Recettes les plus spécifiques d'abord : à confiance égale, l'ordre de
    // la base tranche (une DLL de runtime avant la règle DLL générique).
    // Pour chaque recette, la dernière ligne qui correspond est retenue :
    // c'est l'erreur la plus proche de la fin du journal.
    let mut best: Option<(&Recipe, Confidence, usize)> = None;
    for entry in &db.recipes {
        let require_context = entry.recipe.confidence == Confidence::High;
        let mut matched_line: Option<usize> = None;
        for (index, line) in lines.iter().enumerate() {
            if require_context && !error_context(line) {
                continue;
            }
            if entry
                .patterns
                .iter()
                .any(|pattern| pattern.regex.is_match(line))
            {
                matched_line = Some(index);
            }
        }
        let Some(line_index) = matched_line else {
            continue;
        };
        if best.is_none_or(|(_, confidence, _)| entry.recipe.confidence > confidence) {
            best = Some((&entry.recipe, entry.recipe.confidence, line_index));
        }
    }

    // Un préfixe amputé de `drive_c` est une preuve structurelle forte, sauf
    // si le journal désigne déjà une cause certaine (DLL, runtime, graphe).
    let override_prefix = prefix_broken
        && best
            .as_ref()
            .is_none_or(|(_, confidence, _)| *confidence < Confidence::High);
    if override_prefix
        && let Some(entry) = db.recipes.iter().find(|r| r.recipe.id == "corrupt_prefix")
    {
        let (excerpt, line_number) = fallback_excerpt(&lines);
        return Diagnosis {
            recipe_id: entry.recipe.id.clone(),
            category: entry.recipe.category.clone(),
            confidence: entry.recipe.confidence,
            excerpt,
            line_number,
            dll: None,
            advice: entry.recipe.advice.clone(),
            recipe_version: db.version,
        };
    }

    if let Some((recipe, confidence, line_index)) = best {
        let line = lines.get(line_index).copied().unwrap_or("");
        let mut excerpt = sanitize_line(line);
        if excerpt.is_empty() {
            excerpt = fallback_excerpt(&lines).0;
        }
        let excerpt = truncate_chars(&excerpt, EXCERPT_MAX_CHARS);
        let dll = extract_dll(&lines, line_index);
        return Diagnosis {
            recipe_id: recipe.id.clone(),
            category: recipe.category.clone(),
            confidence,
            excerpt,
            line_number: line_index + 1,
            dll,
            advice: recipe.advice.clone(),
            recipe_version: db.version,
        };
    }

    let (excerpt, line_number) = fallback_excerpt(&lines);
    Diagnosis {
        recipe_id: "unknown".to_string(),
        category: "unknown".to_string(),
        confidence: Confidence::Low,
        excerpt: truncate_chars(&excerpt, EXCERPT_MAX_CHARS),
        line_number,
        dll: extract_dll(&lines, line_number.saturating_sub(1)),
        advice: vec!["unknownCrash".to_string()],
        recipe_version: db.version,
    }
}

fn sanitize_line(line: &str) -> String {
    let masked = crate::session::mask_epic_credentials(line);
    masked
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .trim()
        .to_string()
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn fallback_excerpt(lines: &[&str]) -> (String, usize) {
    let keywords = [
        "err:",
        "error",
        "fail",
        "fatal",
        "exception",
        "crash",
        "abort",
        "wine:",
    ];
    let mut picked: Vec<(usize, &str)> = Vec::new();
    for (index, line) in lines.iter().enumerate().rev() {
        let lower = line.to_ascii_lowercase();
        if keywords.iter().any(|keyword| lower.contains(keyword)) {
            picked.push((index, *line));
            if picked.len() == 3 {
                break;
            }
        }
    }
    if picked.is_empty() {
        for (index, line) in lines.iter().enumerate().rev() {
            if !line.trim().is_empty() {
                picked.push((index, *line));
                if picked.len() == 3 {
                    break;
                }
            }
        }
    }
    picked.reverse();
    let line_number = picked.first().map(|(index, _)| index + 1).unwrap_or(0);
    let joined = picked
        .iter()
        .map(|(_, line)| sanitize_line(line))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    (joined, line_number)
}

fn extract_dll(lines: &[&str], line_index: usize) -> Option<String> {
    static LIB_RE: OnceLock<regex::Regex> = OnceLock::new();
    static DLL_RE: OnceLock<regex::Regex> = OnceLock::new();
    let lib_re = LIB_RE.get_or_init(|| {
        regex::RegexBuilder::new(
            r#"(?:import_dll\s+library|failed to load|could not load|cannot load|unable to load|loadlibrary[^a-z0-9]+|library)\s+[\\"']?([a-z0-9_+.-]+\.dll)"#,
        )
        .case_insensitive(true)
        .build()
        .expect("regex DLL")
    });
    let dll_re = DLL_RE.get_or_init(|| {
        regex::RegexBuilder::new(r"\b([a-z0-9_+.-]+\.dll)\b")
            .case_insensitive(true)
            .build()
            .expect("regex DLL")
    });
    let line = lines.get(line_index).copied().unwrap_or("");
    let start = line_index.saturating_sub(2);
    let end = (line_index + 3).min(lines.len());
    let window = lines
        .get(start..end)
        .map(|slice| slice.join("\n"))
        .unwrap_or_default();
    // La DLL de la ligne retenue est prioritaire sur celles des lignes
    // voisines (une occurrence plus ancienne ne doit pas l'emporter).
    lib_re
        .captures(line)
        .or_else(|| dll_re.captures(line))
        .or_else(|| lib_re.captures(&window))
        .or_else(|| dll_re.captures(&window))
        .and_then(|caps| caps.get(1))
        .map(|matched| matched.as_str().to_ascii_lowercase())
}

fn env_value(env: &[config::EnvVar], name: &str) -> Option<String> {
    env.iter()
        .rev()
        .find(|var| var.name.eq_ignore_ascii_case(name))
        .map(|var| var.value.clone())
}

/// Verbe Winetricks correspondant à une DLL connue, quand il existe.
fn dll_component(dll: &str) -> Option<&'static str> {
    let name = dll.trim().to_ascii_lowercase();
    let stem = name.strip_suffix(".dll").unwrap_or(&name);
    if stem.starts_with("d3dx9") {
        return Some("d3dx9");
    }
    if stem == "d3dx11_43" {
        return Some("d3dx11_43");
    }
    if stem == "d3dcompiler_43" {
        return Some("d3dcompiler_43");
    }
    if stem == "d3dcompiler_47" {
        return Some("d3dcompiler_47");
    }
    if matches!(stem, "xinput1_3" | "xinput9_1_0") {
        return Some("xinput");
    }
    if stem.starts_with("xactengine") || stem == "xaudio2_7" {
        return Some("xact");
    }
    if stem.starts_with("msvcr80") || stem.starts_with("msvcp80") {
        return Some("vcrun2005");
    }
    if stem.starts_with("msvcr90") || stem.starts_with("msvcp90") {
        return Some("vcrun2008");
    }
    if stem.starts_with("msvcr100") || stem.starts_with("msvcp100") {
        return Some("vcrun2010");
    }
    if stem.starts_with("msvcr110") || stem.starts_with("msvcp110") {
        return Some("vcrun2012");
    }
    if stem.starts_with("msvcr120") || stem.starts_with("msvcp120") {
        return Some("vcrun2013");
    }
    if stem.starts_with("vcruntime")
        || stem.starts_with("msvcp")
        || stem.starts_with("msvcr")
        || stem.starts_with("concrt")
        || stem.starts_with("api-ms-win-crt")
    {
        return Some("vcrun2022");
    }
    if stem == "mscoree" {
        return Some("dotnet48");
    }
    if stem.starts_with("physx")
        || stem.starts_with("nxcooking")
        || stem.starts_with("nxfoundation")
    {
        return Some("physx");
    }
    if matches!(stem, "mfplat" | "mfreadwrite" | "wmfcore") {
        return Some("mf");
    }
    None
}

fn winetricks_verbs(diagnosis: &Diagnosis) -> Vec<String> {
    match diagnosis.recipe_id.as_str() {
        "missing_dotnet" => vec!["dotnet48".to_string()],
        "missing_physx" => vec!["physx".to_string()],
        "missing_vcrun" => vec![
            diagnosis
                .dll
                .as_deref()
                .and_then(dll_component)
                .unwrap_or("vcrun2022")
                .to_string(),
        ],
        "missing_dll" => diagnosis
            .dll
            .as_deref()
            .and_then(dll_component)
            .map(|verb| vec![verb.to_string()])
            .unwrap_or_default(),
        "media_foundation" => vec!["mf".to_string()],
        _ => Vec::new(),
    }
}

fn env_fix_for(recipe_id: &str) -> Option<(&'static str, &'static str)> {
    match recipe_id {
        "vulkan" | "dxvk" => Some(("PROTON_USE_WINED3D", "1")),
        "unknown" => Some(("PROTON_LOG", "1")),
        _ => None,
    }
}

/// Vrai si le dossier du jeu contient une DLL portant ce nom (sans tenir compte
/// de la casse), jusqu'à trois niveaux de sous-dossiers.
fn dll_present_in_game(game: &Game, dll: &str) -> bool {
    fn walk(dir: &Path, wanted: &str, depth: usize, seen: &mut usize) -> bool {
        if depth > 3 || *seen > 4000 {
            return false;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        for entry in entries.flatten() {
            *seen += 1;
            if *seen > 4000 {
                return false;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if walk(&entry.path(), wanted, depth + 1, seen) {
                    return true;
                }
            } else if kind.is_file()
                && entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(wanted)
            {
                return true;
            }
        }
        false
    }
    let Some(root) = game.exe_path().parent().map(Path::to_path_buf) else {
        return false;
    };
    if !root.is_dir() || dll.contains('/') || dll.contains('\\') {
        return false;
    }
    let mut seen = 0usize;
    walk(&root, dll, 0, &mut seen)
}

/// Autre runtime Proton lançable que celui actuellement choisi.
fn alternative_runtime(
    game: &Game,
    settings: &Settings,
    runtimes: &[ProtonRuntime],
) -> Option<String> {
    use crate::proton::RuntimeKind;
    let launchable: Vec<&ProtonRuntime> = runtimes
        .iter()
        .filter(|runtime| runtime.kind == RuntimeKind::Proton && runtime.has_proton_script)
        .collect();
    if launchable.is_empty() {
        return None;
    }
    let current = match &game.proton {
        ProtonMode::Runtime(key) => Some(key.clone()),
        _ => settings.default_proton.clone(),
    };
    if let Some(preferred) = crate::proton::suggested_default(runtimes)
        && preferred.kind == RuntimeKind::Proton
        && preferred.has_proton_script
        && Some(&preferred.key) != current.as_ref()
    {
        return Some(preferred.key.clone());
    }
    launchable
        .iter()
        .find(|runtime| Some(&runtime.key) != current.as_ref())
        .map(|runtime| runtime.key.clone())
}

fn unknown_proposals(
    game: &Game,
    settings: &Settings,
    diagnosis: &Diagnosis,
    runtimes: &[ProtonRuntime],
) -> Vec<FixProposal> {
    let mut out = Vec::new();
    let runtime = alternative_runtime(game, settings, runtimes);
    out.push(FixProposal {
        id: "change-proton".to_string(),
        action: FixAction::ChangeProton { runtime },
        destructive: false,
    });
    if let Some((name, value)) = env_fix_for(&diagnosis.recipe_id)
        && env_value(&game.env, name).as_deref() != Some(value)
    {
        out.push(FixProposal {
            id: format!("env:{name}={value}"),
            action: FixAction::SetEnv {
                name: name.to_string(),
                value: value.to_string(),
            },
            destructive: false,
        });
    }
    out
}

/// Correctifs concrets proposés pour un diagnostic, dans l'ordre de la recette.
/// Les correctifs déjà en place (variable identique, override déjà présent)
/// sont omis.
pub fn propose_fixes(
    game: &Game,
    settings: &Settings,
    diagnosis: &Diagnosis,
    runtimes: &[ProtonRuntime],
) -> Vec<FixProposal> {
    if diagnosis.recipe_id == "unknown" {
        return unknown_proposals(game, settings, diagnosis, runtimes);
    }
    let db = recipe_db();
    let Some(entry) = db
        .recipes
        .iter()
        .find(|entry| entry.recipe.id == diagnosis.recipe_id)
    else {
        return unknown_proposals(game, settings, diagnosis, runtimes);
    };
    let mut out: Vec<FixProposal> = Vec::new();
    for kind in &entry.recipe.fixes {
        match kind.as_str() {
            "winetricks" => {
                let verbs = winetricks_verbs(diagnosis);
                if !verbs.is_empty() {
                    out.push(FixProposal {
                        id: format!("winetricks:{}", verbs.join("+")),
                        action: FixAction::Winetricks { verbs },
                        destructive: false,
                    });
                }
            }
            "dll_override" => {
                if let Some(dll) = diagnosis
                    .dll
                    .as_deref()
                    .map(str::trim)
                    .filter(|dll| !dll.is_empty())
                    .map(str::to_ascii_lowercase)
                {
                    let already = config::dll_overrides_from_env(&game.env).iter().any(|row| {
                        config::dll_name_eq(&row.name, &dll) && row.native && row.builtin
                    });
                    if !already && dll_present_in_game(game, &dll) {
                        let stem = dll.strip_suffix(".dll").unwrap_or(&dll).to_string();
                        out.push(FixProposal {
                            id: format!("dll-override:{stem}"),
                            action: FixAction::DllOverride { dll },
                            destructive: false,
                        });
                    }
                }
            }
            "change_proton" => {
                let runtime = alternative_runtime(game, settings, runtimes);
                out.push(FixProposal {
                    id: "change-proton".to_string(),
                    action: FixAction::ChangeProton { runtime },
                    destructive: false,
                });
            }
            "set_env" => {
                if let Some((name, value)) = env_fix_for(&entry.recipe.id)
                    && env_value(&game.env, name).as_deref() != Some(value)
                {
                    out.push(FixProposal {
                        id: format!("env:{name}={value}"),
                        action: FixAction::SetEnv {
                            name: name.to_string(),
                            value: value.to_string(),
                        },
                        destructive: false,
                    });
                }
            }
            "repair_prefix" => out.push(FixProposal {
                id: "repair-prefix".to_string(),
                action: FixAction::RepairPrefix,
                destructive: false,
            }),
            "recreate_prefix" => out.push(FixProposal {
                id: "recreate-prefix".to_string(),
                action: FixAction::RecreatePrefix,
                destructive: true,
            }),
            _ => {}
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Historique par jeu
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FixOutcome {
    /// Appliqué, en attente de la prochaine session du jeu.
    Pending,
    /// La session suivante s'est terminée normalement : le correctif a aidé.
    Helped,
    /// Un crash ou une sortie rapide a suivi : le correctif n'a pas suffi.
    NotHelped,
    /// Annulé par l'utilisateur.
    Undone,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UndoAction {
    RestoreEnv { previous: Vec<config::EnvVar> },
    RestoreProton { previous: ProtonMode },
    RestoreRegistry { prefix: String, backup_dir: String },
    RestorePrefix { original: String, backup: String },
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CrashRecord {
    pub id: String,
    pub game_id: String,
    pub at: i64,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub secs: u64,
    pub stopped_by_user: bool,
    pub recipe_id: String,
    pub category: String,
    pub confidence: String,
    pub excerpt: String,
    pub line_number: usize,
    pub dll: Option<String>,
    pub log_path: String,
}

impl CrashRecord {
    /// Vrai si la session ne s'est pas terminée par un code nul ni par un
    /// arrêt demandé. Un code inconnu sans signal n'est pas une preuve de
    /// crash (par exemple une session lancée par Steam).
    pub fn abnormal(&self) -> bool {
        self.exit_code.is_some_and(|code| code != 0) || self.signal.is_some()
    }

    /// Ouvre automatiquement le diagnostic seulement pour un arrêt anormal
    /// (code non nul ou signal) ; une sortie propre, même avec une cause
    /// identifiée dans le journal, reste dans l'historique sans modale.
    pub fn opens_automatically(&self) -> bool {
        self.abnormal()
    }

    /// Reconstitue le diagnostic complet à partir de l'entrée d'historique et
    /// de la base de recettes courante.
    pub fn diagnosis(&self) -> Diagnosis {
        let db = recipe_db();
        let entry = db.recipes.iter().find(|r| r.recipe.id == self.recipe_id);
        Diagnosis {
            recipe_id: self.recipe_id.clone(),
            category: self.category.clone(),
            confidence: Confidence::from_key(&self.confidence).unwrap_or(Confidence::Low),
            excerpt: self.excerpt.clone(),
            line_number: self.line_number,
            dll: self.dll.clone(),
            advice: entry
                .map(|r| r.recipe.advice.clone())
                .unwrap_or_else(|| vec!["unknownCrash".to_string()]),
            recipe_version: db.version,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FixRecord {
    pub id: String,
    pub crash_id: String,
    pub recipe_id: String,
    pub applied_at: i64,
    pub undone_at: Option<i64>,
    pub outcome: FixOutcome,
    pub action: FixAction,
    pub undo: UndoAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CrashHistory {
    pub version: u32,
    pub game_id: String,
    /// Du plus ancien au plus récent.
    pub entries: Vec<CrashRecord>,
    pub fixes: Vec<FixRecord>,
}

impl Default for CrashHistory {
    fn default() -> Self {
        Self {
            version: 1,
            game_id: String::new(),
            entries: Vec::new(),
            fixes: Vec::new(),
        }
    }
}

impl CrashHistory {
    pub fn latest(&self) -> Option<&CrashRecord> {
        self.entries.last()
    }

    pub fn crash(&self, id: &str) -> Option<&CrashRecord> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn fixes_for(&self, crash_id: &str) -> Vec<&FixRecord> {
        self.fixes
            .iter()
            .filter(|fix| fix.crash_id == crash_id)
            .collect()
    }

    /// Résultat des correctifs appliqués pour un crash : `Helped` l'emporte,
    /// puis `Pending`, puis `NotHelped`. `None` sans correctif (non annulé).
    pub fn crash_outcome(&self, crash_id: &str) -> Option<FixOutcome> {
        let fixes: Vec<&FixRecord> = self
            .fixes
            .iter()
            .filter(|fix| fix.crash_id == crash_id && fix.outcome != FixOutcome::Undone)
            .collect();
        if fixes.iter().any(|fix| fix.outcome == FixOutcome::Helped) {
            Some(FixOutcome::Helped)
        } else if fixes.iter().any(|fix| fix.outcome == FixOutcome::Pending) {
            Some(FixOutcome::Pending)
        } else if !fixes.is_empty() {
            Some(FixOutcome::NotHelped)
        } else {
            None
        }
    }
}

/// Emplacement des historiques et des sauvegardes de préfixes.
#[derive(Debug, Clone)]
pub struct CrashStore {
    pub history_root: PathBuf,
    pub backup_root: PathBuf,
}

impl CrashStore {
    pub fn default_store() -> Self {
        let data = config::data_dir();
        Self {
            history_root: data.join("crashes"),
            backup_root: data.join("prefix-backups"),
        }
    }

    pub fn new(history_root: PathBuf, backup_root: PathBuf) -> Self {
        Self {
            history_root,
            backup_root,
        }
    }
}

fn safe_file_stem(game_id: &str) -> String {
    let clean: String = game_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    let clean = if clean.trim_matches('_').is_empty() {
        "game".to_string()
    } else {
        clean
    };
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in game_id.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{clean}-{hash:016x}")
}

fn history_path_in(store: &CrashStore, game_id: &str) -> PathBuf {
    store
        .history_root
        .join(format!("{}.json", safe_file_stem(game_id)))
}

fn default_history(game_id: &str) -> CrashHistory {
    CrashHistory {
        game_id: game_id.to_string(),
        ..CrashHistory::default()
    }
}

/// Lit l'historique d'un jeu en bornant la lecture réelle : un fichier trop
/// gros, un lien symbolique ou un JSON illisible ne sont pas chargés.
pub fn load_history_in(store: &CrashStore, game_id: &str) -> CrashHistory {
    use std::io::Read as _;
    let path = history_path_in(store, game_id);
    let Ok(meta) = std::fs::symlink_metadata(&path) else {
        return default_history(game_id);
    };
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_HISTORY_BYTES {
        return default_history(game_id);
    }
    let Ok(file) = std::fs::File::open(&path) else {
        return default_history(game_id);
    };
    let mut bytes = Vec::new();
    if file
        .take(MAX_HISTORY_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 > MAX_HISTORY_BYTES
    {
        return default_history(game_id);
    }
    match serde_json::from_slice::<CrashHistory>(&bytes) {
        Ok(mut history) if history.version == 1 => {
            history.game_id = game_id.to_string();
            history
        }
        _ => default_history(game_id),
    }
}

pub fn save_history_in(
    store: &CrashStore,
    game_id: &str,
    history: &CrashHistory,
) -> Result<(), String> {
    std::fs::create_dir_all(&store.history_root)
        .map_err(|error| format!("dossier d'historique non créé : {error}"))?;
    let path = history_path_in(store, game_id);
    ensure_history_rewritable(&path)?;
    #[cfg(test)]
    if FAIL_HISTORY_SAVE.with(|flag| flag.get()) {
        return Err("échec d'écriture simulé".to_string());
    }
    let temp = store.history_root.join(format!(
        ".{}.{}.tmp",
        path.file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("crash"),
        config::new_id()
    ));
    let mut copy = history.clone();
    copy.version = 1;
    copy.game_id = game_id.to_string();
    let bytes = serde_json::to_vec_pretty(&copy).map_err(|error| error.to_string())?;
    let result = (|| -> Result<(), String> {
        use std::io::Write as _;
        let mut file = std::fs::File::create(&temp)
            .map_err(|error| format!("historique non écrit : {error}"))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|error| format!("historique non écrit : {error}"))?;
        drop(file);
        std::fs::rename(&temp, &path).map_err(|error| format!("historique non publié : {error}"))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn undo_backup_path(undo: &UndoAction) -> Option<PathBuf> {
    match undo {
        UndoAction::RestoreRegistry { backup_dir, .. } => Some(PathBuf::from(backup_dir)),
        UndoAction::RestorePrefix { backup, .. } => Some(PathBuf::from(backup)),
        _ => None,
    }
}

/// Chemin absolu normalisé, même si le dossier n'existe pas encore :
/// l'ancêtre existant le plus profond est canonicalisé puis complété.
fn normalized_path(path: &Path) -> PathBuf {
    if let Ok(canonical) = path.canonicalize() {
        return canonical;
    }
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        let Some(name) = probe.file_name().map(|name| name.to_os_string()) else {
            break;
        };
        tail.push(name);
        match probe.parent() {
            Some(parent) if parent != probe => probe = parent.to_path_buf(),
            _ => break,
        }
    }
    let mut base = probe.canonicalize().unwrap_or(probe);
    for part in tail.into_iter().rev() {
        base.push(part);
    }
    base
}

fn path_is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
}

/// Supprime une sauvegarde de préfixe devenue inutile, uniquement si elle est
/// un dossier ordinaire directement rangé dans `store.backup_root`.
fn cleanup_backup(store: &CrashStore, backup: &Path) {
    if path_is_symlink(backup) {
        return;
    }
    let Ok(meta) = std::fs::symlink_metadata(backup) else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    let root = normalized_path(&store.backup_root);
    let Ok(canonical) = backup.canonicalize() else {
        return;
    };
    if canonical.parent() == Some(root.as_path()) {
        let _ = std::fs::remove_dir_all(&canonical);
    }
}

/// Retire les entrées de crash les plus anciennes (aucun fichier concerné).
fn trim_entries(history: &mut CrashHistory) {
    if history.entries.len() > MAX_HISTORY_ENTRIES {
        let excess = history.entries.len() - MAX_HISTORY_ENTRIES;
        history.entries.drain(..excess);
    }
}

/// Retire les correctifs les plus anciens de la liste et renvoie leur fiche :
/// aucune sauvegarde n'est touchée avant que l'historique tronqué soit écrit.
fn trim_fixes(history: &mut CrashHistory) -> Vec<FixRecord> {
    if history.fixes.len() > MAX_FIXES {
        let excess = history.fixes.len() - MAX_FIXES;
        history.fixes.drain(..excess).collect()
    } else {
        Vec::new()
    }
}

/// Supprime les sauvegardes des correctifs retirés de l'historique, seulement
/// après que l'historique tronqué a été enregistré.
fn cleanup_removed_fixes(store: &CrashStore, history: &CrashHistory, removed: &[FixRecord]) {
    for fix in removed {
        let Some(backup) = undo_backup_path(&fix.undo) else {
            continue;
        };
        let still_used = history
            .fixes
            .iter()
            .filter_map(|remaining| undo_backup_path(&remaining.undo))
            .any(|other| other == backup);
        if !still_used {
            cleanup_backup(store, &backup);
        }
    }
}

/// Tronque une copie de l'historique, l'enregistre, puis supprime seulement
/// après une écriture réussie les sauvegardes des correctifs retirés. En cas
/// d'échec, l'historique en mémoire et les sauvegardes restent intacts.
fn trim_and_save_history(
    store: &CrashStore,
    game_id: &str,
    history: &mut CrashHistory,
) -> Result<(), String> {
    let mut trimmed = history.clone();
    trim_entries(&mut trimmed);
    let removed = trim_fixes(&mut trimmed);
    save_history_in(store, game_id, &trimmed)?;
    cleanup_removed_fixes(store, &trimmed, &removed);
    *history = trimmed;
    Ok(())
}

/// Tronque l'historique et supprime les sauvegardes des correctifs retirés.
#[cfg(test)]
fn trim_history(store: &CrashStore, history: &mut CrashHistory) {
    trim_entries(history);
    let removed = trim_fixes(history);
    cleanup_removed_fixes(store, history, &removed);
}

/// Historique d'un jeu dans le stockage par défaut.
pub fn load_history(game_id: &str) -> CrashHistory {
    load_history_in(&CrashStore::default_store(), game_id)
}

/// Enregistre l'historique d'un jeu dans le stockage par défaut.
pub fn save_history(game_id: &str, history: &CrashHistory) -> Result<(), String> {
    save_history_in(&CrashStore::default_store(), game_id, history)
}

// ---------------------------------------------------------------------------
// Capture d'une fin de session
// ---------------------------------------------------------------------------

/// Ce qui entoure la fin d'une session : identité du jeu, sortie du processus
/// et journal capturé.
pub struct SessionEnd<'a> {
    pub game: &'a Game,
    pub settings: &'a Settings,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub secs: u64,
    pub stopped_by_user: bool,
    pub log_text: &'a str,
    pub log_path: &'a Path,
    pub now: i64,
}

/// Vrai si le préfixe Proton du jeu existe mais n'a plus de `drive_c`.
pub fn prefix_broken(game: &Game, settings: &Settings) -> bool {
    if !crate::proton::looks_windows(&game.exe_path()) {
        return false;
    }
    let prefix = game.wine_prefix_path(settings);
    prefix.is_dir() && !prefix.join("drive_c").is_dir()
}

/// Lit la fin du journal de session (au plus [`MAX_LOG_BYTES`] octets réels,
/// même si le fichier grandit pendant la lecture).
pub fn read_log_text(path: &Path) -> Option<String> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    let len = meta.len();
    let mut file = file;
    if len > MAX_LOG_BYTES {
        file.seek(SeekFrom::Start(len - MAX_LOG_BYTES)).ok()?;
    }
    let capacity = len.min(MAX_LOG_BYTES) as usize;
    let mut bytes = Vec::with_capacity(capacity);
    file.take(MAX_LOG_BYTES).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Enregistre un crash si la session s'est terminée anormalement ou trop vite.
/// Une session normale soldate les correctifs en attente comme « aidé ».
pub fn record_session_crash_in(store: &CrashStore, info: &SessionEnd<'_>) -> Option<CrashRecord> {
    if info.stopped_by_user {
        return None;
    }
    let abnormal = info.exit_code.is_some_and(|code| code != 0) || info.signal.is_some();
    let fast = info.secs < FAST_EXIT_SECS;
    // Un correctif ne peut être soldé que s'il a été appliqué avant le début
    // de la session : un correctif posé pendant la partie reste en attente.
    let session_start = info.now.saturating_sub(info.secs as i64);
    if !abnormal && !fast {
        let mut history = load_history_in(store, &info.game.id);
        let mut changed = false;
        for fix in &mut history.fixes {
            if fix.outcome == FixOutcome::Pending && fix.applied_at < session_start {
                fix.outcome = FixOutcome::Helped;
                changed = true;
            }
        }
        if changed {
            let _ = save_history_in(store, &info.game.id, &history);
        }
        return None;
    }
    let diagnosis = analyze(info.log_text, prefix_broken(info.game, info.settings));
    // Une sortie rapide propre (code 0, aucun signal) peut être un lanceur qui
    // rend la main : seule une sortie anormale rend le diagnostic définitif et
    // solde les correctifs en attente comme non aidants.
    let definite = abnormal;
    let record = CrashRecord {
        id: config::new_id(),
        game_id: info.game.id.clone(),
        at: info.now,
        exit_code: info.exit_code,
        signal: info.signal,
        secs: info.secs,
        stopped_by_user: false,
        recipe_id: diagnosis.recipe_id.clone(),
        category: diagnosis.category.clone(),
        confidence: diagnosis.confidence.key().to_string(),
        excerpt: diagnosis.excerpt.clone(),
        line_number: diagnosis.line_number,
        dll: diagnosis.dll.clone(),
        log_path: info.log_path.display().to_string(),
    };
    let mut history = load_history_in(store, &info.game.id);
    history.entries.push(record.clone());
    if definite {
        for fix in &mut history.fixes {
            if fix.outcome == FixOutcome::Pending && fix.applied_at < session_start {
                fix.outcome = FixOutcome::NotHelped;
            }
        }
    }
    trim_entries(&mut history);
    let removed = trim_fixes(&mut history);
    // Les sauvegardes des correctifs retirés ne sont supprimées qu'après
    // l'écriture réussie de l'historique tronqué.
    if save_history_in(store, &info.game.id, &history).is_ok() {
        cleanup_removed_fixes(store, &history, &removed);
    }
    Some(record)
}

/// Variante pratique pour l'interface : lit le journal de session du jeu dans
/// le stockage par défaut.
pub fn record_session_crash(
    game: &Game,
    settings: &Settings,
    exit_code: Option<i32>,
    signal: Option<i32>,
    secs: u64,
    stopped_by_user: bool,
    now: i64,
) -> Option<CrashRecord> {
    let log_path = config::session_log(&game.id);
    let log_text = read_log_text(&log_path).unwrap_or_default();
    let store = CrashStore::default_store();
    record_session_crash_in(
        &store,
        &SessionEnd {
            game,
            settings,
            exit_code,
            signal,
            secs,
            stopped_by_user,
            log_text: &log_text,
            log_path: &log_path,
            now,
        },
    )
}

/// Un historique existant mais illisible, trop gros ou remplacé par un lien
/// n'est jamais écrasé : l'écriture refuse et le fichier reste en place.
fn ensure_history_rewritable(path: &Path) -> Result<(), String> {
    use std::io::Read as _;
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Historique illisible : {error}")),
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(format!(
            "Historique refusé : {} n'est pas un fichier ordinaire.",
            path.display()
        ));
    }
    if meta.len() > MAX_HISTORY_BYTES {
        return Err(format!(
            "Historique corrompu : {} dépasse la taille maximale ; il n'est pas réécrit.",
            path.display()
        ));
    }
    let file =
        std::fs::File::open(path).map_err(|error| format!("Historique illisible : {error}"))?;
    let mut bytes = Vec::new();
    let mut reader = file.take(MAX_HISTORY_BYTES + 1);
    if reader.read_to_end(&mut bytes).is_err() || bytes.len() as u64 > MAX_HISTORY_BYTES {
        return Err(format!(
            "Historique corrompu : {} n'est pas réécrit (fichier conservé).",
            path.display()
        ));
    }
    match serde_json::from_slice::<CrashHistory>(&bytes) {
        Ok(history) if history.version == 1 => Ok(()),
        _ => Err(format!(
            "Historique corrompu : {} n'est pas réécrit (fichier conservé).",
            path.display()
        )),
    }
}

/// Analyse à la demande le journal courant d'un jeu et l'inscrit dans
/// l'historique (sans doublon si le dernier diagnostic est identique).
pub fn analyze_last_log_in(
    store: &CrashStore,
    game: &Game,
    settings: &Settings,
    now: i64,
) -> Result<CrashRecord, String> {
    let log_path = config::session_log(&game.id);
    let log_text = read_log_text(&log_path)
        .ok_or_else(|| "Aucun journal de session pour ce jeu.".to_string())?;
    let diagnosis = analyze(&log_text, prefix_broken(game, settings));
    let mut history = load_history_in(store, &game.id);
    if let Some(last) = history.entries.last()
        && last.recipe_id == diagnosis.recipe_id
        && last.excerpt == diagnosis.excerpt
    {
        return Ok(last.clone());
    }
    let record = CrashRecord {
        id: config::new_id(),
        game_id: game.id.clone(),
        at: now,
        exit_code: None,
        signal: None,
        secs: 0,
        stopped_by_user: false,
        recipe_id: diagnosis.recipe_id.clone(),
        category: diagnosis.category.clone(),
        confidence: diagnosis.confidence.key().to_string(),
        excerpt: diagnosis.excerpt.clone(),
        line_number: diagnosis.line_number,
        dll: diagnosis.dll.clone(),
        log_path: log_path.display().to_string(),
    };
    history.entries.push(record.clone());
    trim_and_save_history(store, &game.id, &mut history)?;
    Ok(record)
}

/// Variante de [`analyze_last_log_in`] avec le stockage par défaut.
pub fn analyze_last_log(game: &Game, settings: &Settings, now: i64) -> Result<CrashRecord, String> {
    analyze_last_log_in(&CrashStore::default_store(), game, settings, now)
}

// ---------------------------------------------------------------------------
// Application et annulation des correctifs
// ---------------------------------------------------------------------------

fn backup_registry(
    store: &CrashStore,
    game_id: &str,
    prefix: &Path,
    fix_id: &str,
) -> Result<PathBuf, String> {
    let dir = store
        .backup_root
        .join(format!("{}-{fix_id}", safe_file_stem(game_id)));
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("sauvegarde du registre non créée : {error}"))?;
    for name in REGISTRY_FILES {
        let source = prefix.join(name);
        // Ne jamais suivre un lien symbolique vers un fichier hors du préfixe.
        let Ok(meta) = std::fs::symlink_metadata(&source) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        std::fs::copy(&source, dir.join(name)).map_err(|error| {
            let _ = std::fs::remove_dir_all(&dir);
            format!("sauvegarde de {name} impossible : {error}")
        })?;
    }
    Ok(dir)
}

/// Refuse un fichier symbolique et indique si un fichier ordinaire existe.
fn regular_file_or_missing(path: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(format!(
            "Lien symbolique refusé dans le préfixe : {}",
            path.display()
        )),
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("{} illisible : {error}", path.display())),
    }
}

/// Répertoire de sauvegarde attendu pour ce jeu et ce correctif : un dossier
/// ordinaire directement rangé dans `store.backup_root`.
fn validated_backup_dir(
    store: &CrashStore,
    game_id: &str,
    fix_id: &str,
    raw: &Path,
) -> Result<PathBuf, String> {
    let Ok(meta) = std::fs::symlink_metadata(raw) else {
        return Err("Sauvegarde du préfixe introuvable.".to_string());
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("La sauvegarde du préfixe n'est pas un dossier ordinaire.".to_string());
    }
    let root = normalized_path(&store.backup_root);
    let canonical = raw
        .canonicalize()
        .map_err(|error| format!("Sauvegarde du préfixe illisible : {error}"))?;
    let expected_name = format!("{}-{fix_id}", safe_file_stem(game_id));
    if canonical.parent() != Some(root.as_path())
        || canonical.file_name().and_then(|name| name.to_str()) != Some(expected_name.as_str())
    {
        return Err("Sauvegarde hors du dossier prévu par Quark : annulation refusée.".to_string());
    }
    Ok(canonical)
}

/// Refuse qu'un élément sensible du préfixe (`pfx`, `drive_c`, registres) soit
/// un lien symbolique : il pourrait pointer hors du préfixe.
fn reject_prefix_symlinks(prefix: &Path) -> Result<(), String> {
    let mut candidates = vec![prefix.to_path_buf()];
    for relative in [
        "pfx",
        "drive_c",
        "system.reg",
        "user.reg",
        "userdef.reg",
        "pfx/drive_c",
        "pfx/system.reg",
        "pfx/user.reg",
        "pfx/userdef.reg",
    ] {
        candidates.push(prefix.join(relative));
    }
    for path in candidates {
        if std::fs::symlink_metadata(&path)
            .map(|metadata| metadata.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(format!(
                "Lien symbolique refusé dans le préfixe : {}",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Autre jeu de la bibliothèque qui utilise le même préfixe (ou un préfixe
/// parent/enfant de celui-ci) : le modifier toucherait aussi ce jeu.
fn shared_prefix_owner(
    library: &Library,
    game: &Game,
    settings: &Settings,
    prefix: &Path,
) -> Option<String> {
    let canonical = normalized_path(prefix);
    for other in &library.games {
        if other.id == game.id {
            continue;
        }
        let mut paths = vec![
            other.prefix_path(settings),
            other.wine_prefix_path(settings),
        ];
        for installation in &other.installations {
            if let Some(path) = installation
                .prefix
                .as_deref()
                .map(str::trim)
                .filter(|path| !path.is_empty())
            {
                let root = PathBuf::from(config::expand_tilde(path));
                paths.push(root.join("pfx"));
                paths.push(root);
            }
        }
        for path in paths {
            let key = normalized_path(&path);
            if key == canonical || key.starts_with(&canonical) || canonical.starts_with(&key) {
                return Some(other.name.clone());
            }
        }
    }
    None
}

/// Préfixe isolé d'un jeu, jamais la racine des préfixes ni un dossier
/// utilisateur, jamais partagé avec un autre jeu. `require_exists` exige que
/// le dossier existe encore (réparation, recréation, Winetricks) ; l'undo
/// l'accepte absent car la recréation l'a déplacé en sauvegarde.
fn safe_prefix_dir(
    library: &Library,
    game: &Game,
    settings: &Settings,
    require_exists: bool,
) -> Result<PathBuf, String> {
    let dir = game.prefix_path(settings);
    if std::fs::symlink_metadata(&dir).is_ok() && !dir.is_dir() {
        return Err("Ce préfixe n'est pas un dossier ordinaire.".to_string());
    }
    if require_exists && !dir.is_dir() {
        return Err("Préfixe absent : rien à recréer.".to_string());
    }
    reject_prefix_symlinks(&dir)?;
    let canonical = if dir.exists() {
        dir.canonicalize()
            .map_err(|error| format!("Préfixe illisible : {error}"))?
    } else {
        normalized_path(&dir)
    };
    let roots = [
        config::prefix_root(),
        config::data_dir(),
        config::config_dir(),
        config::home_dir(),
    ];
    if dir.parent().is_none() || roots.iter().any(|root| normalized_path(root) == canonical) {
        return Err("Ce dossier n'est pas un préfixe de jeu isolé.".to_string());
    }
    // Un préfixe ne doit jamais contenir le jeu, ni être rangé dedans :
    // le modifier ou le recréer déplacerait sinon les fichiers du jeu.
    let mut game_paths = vec![game.exe_path()];
    for installation in &game.installations {
        if !installation.exe.trim().is_empty() {
            game_paths.push(PathBuf::from(config::expand_tilde(&installation.exe)));
        }
        if let Some(path) = installation
            .path
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
        {
            game_paths.push(PathBuf::from(config::expand_tilde(path)));
        }
    }
    for path in &game_paths {
        let key = normalized_path(path);
        if key.starts_with(&canonical) || canonical.starts_with(&key) {
            return Err(
                "Ce dossier contient le jeu ou vit dans son dossier : il ne peut pas être utilisé comme préfixe."
                    .to_string(),
            );
        }
    }
    if let Some(other) = shared_prefix_owner(library, game, settings, &dir) {
        return Err(format!(
            "Ce préfixe est partagé avec le jeu « {other} » : le modifier ou le recréer depuis ce jeu est refusé."
        ));
    }
    // Seuls les dossiers qui ressemblent à un préfixe Wine ou Proton (dossier
    // `pfx`, `drive_c` ou registres) peuvent être déplacés en sauvegarde.
    if require_exists || dir.exists() {
        let pfx = dir.join("pfx");
        let looks_like_prefix = dir.join("drive_c").is_dir()
            || pfx.is_dir()
            || dir.join("user.reg").is_file()
            || pfx.join("user.reg").is_file();
        if !looks_like_prefix {
            return Err("Ce dossier ne ressemble pas à un préfixe Wine isolé.".to_string());
        }
    }
    Ok(dir)
}

/// Applique un correctif confirmé, l'inscrit dans l'historique avec sa
/// sauvegarde pour pouvoir l'annuler, et renvoie l'entrée créée.
pub fn apply_fix_in(
    store: &CrashStore,
    library: &mut Library,
    game_id: &str,
    crash_id: &str,
    proposal: &FixProposal,
    now: i64,
) -> Result<FixRecord, String> {
    let settings = library.settings.clone();
    let game = library
        .get(game_id)
        .cloned()
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    let fix_id = config::new_id();
    let mut history = load_history_in(store, game_id);
    let recipe_id = history
        .crash(crash_id)
        .map(|record| record.recipe_id.clone())
        .unwrap_or_default();
    let undo: UndoAction;
    let mut backup_created: Option<PathBuf> = None;
    let mut new_env: Option<Vec<config::EnvVar>> = None;
    let mut new_proton: Option<ProtonMode> = None;
    let mut winetricks_verbs: Option<Vec<String>> = None;
    let mut repair_targets: Option<(PathBuf, Vec<PathBuf>, Vec<PathBuf>, PathBuf)> = None;
    let mut recreate: Option<(PathBuf, PathBuf)> = None;

    // Phase 1 : valider, préparer la sauvegarde et l'action d'annulation,
    // sans encore modifier le jeu ni le préfixe.
    match &proposal.action {
        FixAction::Winetricks { verbs } => {
            let root = safe_prefix_dir(library, &game, &settings, true)?;
            let prefix = game.wine_prefix_path(&settings);
            let root_key = normalized_path(&root);
            if path_is_symlink(&prefix)
                || !prefix.is_dir()
                || !normalized_path(&prefix).starts_with(&root_key)
                || !prefix.join("drive_c").is_dir()
            {
                return Err(format!(
                    "Préfixe introuvable ou non initialisé : {}",
                    prefix.display()
                ));
            }
            let backup = backup_registry(store, game_id, &prefix, &fix_id)?;
            backup_created = Some(backup.clone());
            undo = UndoAction::RestoreRegistry {
                prefix: prefix.display().to_string(),
                backup_dir: backup.display().to_string(),
            };
            winetricks_verbs = Some(verbs.clone());
        }
        FixAction::DllOverride { dll } => {
            let previous = game.env.clone();
            let mut env = game.env.clone();
            let mut overrides = config::dll_overrides_from_env(&env);
            let entry = config::DllOverride {
                name: dll.clone(),
                native: true,
                builtin: true,
            };
            if let Some(existing) = overrides
                .iter_mut()
                .find(|row| config::dll_name_eq(&row.name, dll))
            {
                *existing = entry;
            } else {
                overrides.push(entry);
            }
            config::set_dll_overrides(&mut env, &overrides);
            new_env = Some(env);
            undo = UndoAction::RestoreEnv { previous };
        }
        FixAction::ChangeProton { runtime } => {
            let Some(runtime) = runtime
                .as_deref()
                .map(str::trim)
                .filter(|runtime| !runtime.is_empty())
            else {
                return Err("Aucun autre runtime Proton n'est installé.".to_string());
            };
            undo = UndoAction::RestoreProton {
                previous: game.proton.clone(),
            };
            new_proton = Some(ProtonMode::Runtime(runtime.to_string()));
        }
        FixAction::SetEnv { name, value } => {
            let previous = game.env.clone();
            let mut env = game.env.clone();
            env.retain(|var| !var.name.eq_ignore_ascii_case(name));
            env.push(config::EnvVar::new(name.clone(), value.clone()));
            new_env = Some(env);
            undo = UndoAction::RestoreEnv { previous };
        }
        FixAction::RepairPrefix => {
            let root = safe_prefix_dir(library, &game, &settings, true)?;
            let prefix = game.wine_prefix_path(&settings);
            let root_key = normalized_path(&root);
            if path_is_symlink(&prefix)
                || !prefix.is_dir()
                || !normalized_path(&prefix).starts_with(&root_key)
            {
                return Err(format!("Préfixe introuvable : {}", prefix.display()));
            }
            let mut registry: Vec<PathBuf> = Vec::new();
            for name in REGISTRY_FILES {
                let path = prefix.join(name);
                if regular_file_or_missing(&path)? {
                    registry.push(path);
                }
            }
            let mut locks: Vec<PathBuf> = Vec::new();
            let wine_lock = prefix.join("pfx.lock");
            if regular_file_or_missing(&wine_lock)? {
                locks.push(wine_lock);
            }
            // Le verrou du dossier parent n'est touché que si ce parent est
            // bien la racine du préfixe du jeu (déjà validée), jamais au-delà.
            if prefix != root {
                let parent_lock = root.join("pfx.lock");
                if regular_file_or_missing(&parent_lock)? {
                    locks.push(parent_lock);
                }
            }
            let backup = backup_registry(store, game_id, &prefix, &fix_id)?;
            backup_created = Some(backup.clone());
            undo = UndoAction::RestoreRegistry {
                prefix: prefix.display().to_string(),
                backup_dir: backup.display().to_string(),
            };
            repair_targets = Some((prefix, registry, locks, backup));
        }
        FixAction::RecreatePrefix => {
            let original = safe_prefix_dir(library, &game, &settings, true)?;
            std::fs::create_dir_all(&store.backup_root)
                .map_err(|error| format!("sauvegarde du préfixe non créée : {error}"))?;
            if path_is_symlink(&store.backup_root) {
                return Err(
                    "Le dossier des sauvegardes de préfixe est un lien symbolique.".to_string(),
                );
            }
            let backup = store
                .backup_root
                .join(format!("{}-{fix_id}", safe_file_stem(game_id)));
            if backup.exists() || std::fs::symlink_metadata(&backup).is_ok() {
                return Err("Une sauvegarde existe déjà à cet emplacement.".to_string());
            }
            undo = UndoAction::RestorePrefix {
                original: original.display().to_string(),
                backup: backup.display().to_string(),
            };
            recreate = Some((original, backup));
        }
    }

    // Phase 2 : enregistrer l'historique (avec la sauvegarde) AVANT de muter.
    let record = FixRecord {
        id: fix_id.clone(),
        crash_id: crash_id.to_string(),
        recipe_id,
        applied_at: now,
        undone_at: None,
        outcome: FixOutcome::Pending,
        action: proposal.action.clone(),
        undo,
    };
    history.fixes.push(record.clone());
    // Enregistrer d'abord l'entrée : la troncature et la suppression des
    // anciennes sauvegardes n'ont lieu qu'après une écriture réussie.
    if let Err(error) = save_history_in(store, game_id, &history) {
        history.fixes.retain(|entry| entry.id != fix_id);
        if let Some(backup) = &backup_created {
            cleanup_backup(store, backup);
        }
        return Err(format!(
            "Historique non enregistré, correctif annulé : {error}"
        ));
    }
    let mut trimmed = history.clone();
    trim_entries(&mut trimmed);
    let removed = trim_fixes(&mut trimmed);
    if (!removed.is_empty() || trimmed.entries.len() != history.entries.len())
        && save_history_in(store, game_id, &trimmed).is_ok()
    {
        cleanup_removed_fixes(store, &trimmed, &removed);
        history = trimmed;
    }

    // Phase 3 : appliquer. Un échec sans mutation retire l'entrée et la
    // sauvegarde ; un échec après mutation partielle conserve les deux pour
    // que l'annulation reste possible.
    let rollback = |history: &mut CrashHistory, backup: &Option<PathBuf>| -> Result<(), String> {
        let mut next = history.clone();
        next.fixes.retain(|entry| entry.id != fix_id);
        save_history_in(store, game_id, &next)?;
        *history = next;
        if let Some(backup) = backup {
            cleanup_backup(store, backup);
        }
        Ok(())
    };
    let keep_partial = |history: &mut CrashHistory, error: String| -> String {
        if let Some(entry) = history.fixes.iter_mut().find(|entry| entry.id == fix_id) {
            entry.outcome = FixOutcome::NotHelped;
        }
        let _ = save_history_in(store, game_id, history);
        format!(
            "{error} Le correctif reste dans l'historique avec sa sauvegarde : annule-le pour revenir à l'état précédent."
        )
    };
    if let Some(verbs) = winetricks_verbs {
        if let Err(error) = crate::winetricks::run_verbs(&game, &settings, &verbs) {
            // Winetricks a pu modifier le préfixe avant d'échouer : l'entrée et
            // sa sauvegarde restent disponibles pour l'annulation.
            return Err(keep_partial(&mut history, error));
        }
    } else if let Some((prefix, registry, locks, backup)) = repair_targets {
        let mut changed = false;
        for path in registry.iter().chain(locks.iter()) {
            if path.is_file() {
                if let Err(error) = std::fs::remove_file(path) {
                    // Remet les registres sauvegardés en place, sans supprimer
                    // la sauvegarde ni l'entrée : l'annulation reste possible.
                    let mut restore = String::new();
                    for name in REGISTRY_FILES {
                        let saved = backup.join(name);
                        if saved.is_file()
                            && let Err(copy_error) = std::fs::copy(&saved, prefix.join(name))
                        {
                            restore = format!(" (registre non restauré : {copy_error})");
                        }
                    }
                    let message = format!("{} non retiré : {error}{restore}", path.display());
                    return Err(keep_partial(&mut history, message));
                }
                changed = true;
            }
        }
        if !changed {
            let message =
                "Le préfixe ne contient aucun fichier de registre ni verrou à réparer.".to_string();
            return Err(match rollback(&mut history, &backup_created) {
                Ok(()) => message,
                Err(error) => format!("{message} {error}"),
            });
        }
    } else if let Some((original, backup)) = recreate {
        if let Err(error) = crate::disk::move_dir_verified(&original, &backup) {
            // Si une copie vérifiée subsiste (suppression partielle de la
            // source), elle n'est jamais effacée : l'entrée reste annulable.
            if std::fs::symlink_metadata(&backup).is_err() {
                let _ = rollback(&mut history, &backup_created);
                return Err(error);
            }
            return Err(keep_partial(&mut history, error));
        }
    } else {
        let current = library
            .get_mut(game_id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        if let Some(env) = new_env {
            current.env = env;
        }
        if let Some(proton) = new_proton {
            current.proton = proton;
        }
    }
    Ok(record)
}

/// Variable d'environnement modifiée par un correctif, s'il y en a une.
fn env_fix_name(action: &FixAction) -> Option<&str> {
    match action {
        FixAction::SetEnv { name, .. } => Some(name.as_str()),
        FixAction::DllOverride { .. } => Some(config::DLL_OVERRIDES_VAR),
        _ => None,
    }
}

/// Remplace dans `env` la seule variable `name` par sa valeur dans
/// `reference` (ou la retire si elle y est absente). Les autres variables,
/// y compris une modification concurrente, restent en place.
fn replace_env_var(env: &mut Vec<config::EnvVar>, reference: &[config::EnvVar], name: &str) {
    let value = reference
        .iter()
        .rev()
        .find(|var| var.name.eq_ignore_ascii_case(name))
        .cloned();
    env.retain(|var| !var.name.eq_ignore_ascii_case(name));
    if let Some(var) = value {
        env.push(var);
    }
}

/// Reporte sur la fiche courante les seuls champs qu'un correctif Crash
/// Doctor a réellement modifiés : `SetEnv` et `DllOverride` ne remplacent que
/// leur variable, `ChangeProton` que le runtime, et les correctifs de préfixe
/// aucun champ. Le reste de la fiche, y compris une modification concurrente,
/// est conservé ; une annulation ne restaure de même que le champ concerné.
pub fn merge_fix_result(library: &mut Library, game_id: &str, updated: &Game, record: &FixRecord) {
    let Some(current) = library.get_mut(game_id) else {
        return;
    };
    if record.outcome == FixOutcome::Undone {
        match &record.undo {
            UndoAction::RestoreEnv { previous } => {
                if let Some(name) = env_fix_name(&record.action) {
                    replace_env_var(&mut current.env, previous, name);
                }
            }
            UndoAction::RestoreProton { .. } => {
                current.proton = updated.proton.clone();
            }
            UndoAction::RestoreRegistry { .. }
            | UndoAction::RestorePrefix { .. }
            | UndoAction::None => {}
        }
        return;
    }
    match &record.action {
        FixAction::SetEnv { name, .. } => {
            replace_env_var(&mut current.env, &updated.env, name);
        }
        FixAction::DllOverride { .. } => {
            replace_env_var(&mut current.env, &updated.env, config::DLL_OVERRIDES_VAR);
        }
        FixAction::ChangeProton { .. } => {
            current.proton = updated.proton.clone();
        }
        FixAction::Winetricks { .. } | FixAction::RepairPrefix | FixAction::RecreatePrefix => {}
    }
}

/// Variante de [`apply_fix_in`] avec le stockage par défaut.
pub fn apply_fix(
    library: &mut Library,
    game_id: &str,
    crash_id: &str,
    proposal: &FixProposal,
    now: i64,
) -> Result<FixRecord, String> {
    apply_fix_in(
        &CrashStore::default_store(),
        library,
        game_id,
        crash_id,
        proposal,
        now,
    )
}

/// Chemin concerné par l'annulation d'un correctif, à afficher dans la
/// confirmation avant d'agir (préfixe pour les correctifs de préfixe).
pub fn undo_path(undo: &UndoAction) -> Option<&str> {
    match undo {
        UndoAction::RestoreRegistry { prefix, .. } => Some(prefix.as_str()),
        UndoAction::RestorePrefix { original, .. } => Some(original.as_str()),
        _ => None,
    }
}

/// Annule un correctif : restaure les réglages ou le préfixe sauvegardé.
pub fn undo_fix_in(
    store: &CrashStore,
    library: &mut Library,
    game_id: &str,
    fix_id: &str,
    now: i64,
) -> Result<FixRecord, String> {
    let settings = library.settings.clone();
    let game = library
        .get(game_id)
        .cloned()
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    let mut history = load_history_in(store, game_id);
    let index = history
        .fixes
        .iter()
        .position(|fix| fix.id == fix_id)
        .ok_or_else(|| "Correctif introuvable.".to_string())?;
    if history.fixes[index].outcome == FixOutcome::Undone {
        return Err("Ce correctif est déjà annulé.".to_string());
    }
    let undo = history.fixes[index].undo.clone();
    let mut replaced: Option<PathBuf> = None;
    match &undo {
        UndoAction::RestoreRegistry { prefix, backup_dir } => {
            let prefix = PathBuf::from(prefix);
            // Le préfixe restauré doit être un préfixe isolé du jeu (jamais
            // partagé avec un autre jeu, jamais un lien) et celui attendu.
            let root = safe_prefix_dir(library, &game, &settings, false)?;
            let expected = normalized_path(&game.wine_prefix_path(&settings));
            let normalized_prefix = normalized_path(&prefix);
            let allowed = normalized_prefix == expected
                && (normalized_prefix == normalized_path(&root)
                    || normalized_prefix == normalized_path(&root.join("pfx")));
            if prefix.components().count() < 3
                || !allowed
                || path_is_symlink(&prefix)
                || (prefix.exists() && !prefix.is_dir())
            {
                return Err(
                    "Chemin de préfixe inattendu dans l'historique : annulation refusée."
                        .to_string(),
                );
            }
            reject_prefix_symlinks(&prefix)?;
            let backup = validated_backup_dir(store, game_id, fix_id, Path::new(backup_dir))?;
            std::fs::create_dir_all(&prefix)
                .map_err(|error| format!("préfixe non recréé : {error}"))?;
            let entries = std::fs::read_dir(&backup)
                .map_err(|error| format!("sauvegarde illisible : {error}"))?;
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name_str) = name.to_str() else {
                    continue;
                };
                if !REGISTRY_FILES.contains(&name_str) {
                    continue;
                }
                // `file_type` ne suit pas les liens symboliques.
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if !kind.is_file() {
                    continue;
                }
                let target = prefix.join(&name);
                // Une destination symbolique est refusée : regular_file_or_missing
                // rejette les liens, copy remplace un fichier ordinaire.
                regular_file_or_missing(&target)?;
                let temp = prefix.join(format!(".{name_str}.{}.tmp", config::new_id()));
                std::fs::copy(entry.path(), &temp)
                    .map_err(|error| format!("restauration du registre impossible : {error}"))?;
                std::fs::rename(&temp, &target)
                    .map_err(|error| format!("restauration du registre impossible : {error}"))?;
            }
        }
        UndoAction::RestorePrefix { original, backup } => {
            let original = PathBuf::from(original);
            // `safe_prefix_dir` exige un préfixe isolé, non partagé et sans
            // lien symbolique ; le dossier peut avoir été déplacé en sauvegarde.
            let root = safe_prefix_dir(library, &game, &settings, false)?;
            let expected = normalized_path(&game.prefix_path(&settings));
            if original.components().count() < 3
                || normalized_path(&original) != normalized_path(&root)
                || normalized_path(&original) != expected
                || path_is_symlink(&original)
                || (original.exists() && !original.is_dir())
            {
                return Err(
                    "Chemin de préfixe inattendu dans l'historique : annulation refusée."
                        .to_string(),
                );
            }
            reject_prefix_symlinks(&original)?;
            let backup = validated_backup_dir(store, game_id, fix_id, Path::new(backup))?;
            if original.exists() {
                let parent = backup.parent().unwrap_or(Path::new("."));
                let moved = parent.join(format!("remplace-{fix_id}"));
                if std::fs::symlink_metadata(&moved).is_ok() {
                    return Err("Emplacement de remplacement déjà occupé.".to_string());
                }
                crate::disk::move_dir_verified(&original, &moved)?;
                replaced = Some(moved);
            }
            let parent = original
                .parent()
                .ok_or_else(|| "Chemin de préfixe invalide.".to_string())?;
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("dossier du préfixe non créé : {error}"))?;
            if let Err(error) = crate::disk::move_dir_verified(&backup, &original) {
                // Remet le préfixe remplacé à sa place si la restauration échoue.
                if let Some(moved) = &replaced
                    && !original.exists()
                {
                    let _ = std::fs::rename(moved, &original);
                }
                return Err(error);
            }
        }
        UndoAction::RestoreEnv { .. } | UndoAction::RestoreProton { .. } | UndoAction::None => {}
    }
    match undo {
        UndoAction::RestoreEnv { previous } => {
            if let Some(target) = library.get_mut(game_id) {
                target.env = previous;
            }
        }
        UndoAction::RestoreProton { previous } => {
            if let Some(target) = library.get_mut(game_id) {
                target.proton = previous;
            }
        }
        _ => {}
    }
    let record = &mut history.fixes[index];
    record.outcome = FixOutcome::Undone;
    record.undone_at = Some(now);
    let record = record.clone();
    save_history_in(store, game_id, &history)?;
    // Le dossier remplacé (préfixe généré par Quark) n'est retiré qu'après
    // l'enregistrement de l'annulation.
    if let Some(moved) = replaced {
        cleanup_backup(store, &moved);
    }
    Ok(record)
}

/// Variante de [`undo_fix_in`] avec le stockage par défaut.
pub fn undo_fix(
    library: &mut Library,
    game_id: &str,
    fix_id: &str,
    now: i64,
) -> Result<FixRecord, String> {
    undo_fix_in(&CrashStore::default_store(), library, game_id, fix_id, now)
}

#[cfg(test)]
thread_local! {
    static FAIL_HISTORY_SAVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proton::RuntimeKind;

    fn temp_store(tag: &str) -> (CrashStore, PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "quark-crash-{tag}-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        let store = CrashStore::new(root.join("crashes"), root.join("prefix-backups"));
        (store, root)
    }

    fn fake_game(dir: &Path, prefix: &Path) -> Game {
        let exe = dir.join("game.exe");
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(&exe, b"MZ").unwrap();
        let mut game = Game::new("Jeu test", exe.display().to_string());
        game.id = "jeu-test".to_string();
        game.prefix = Some(prefix.display().to_string());
        game
    }

    fn runtime(key: &str, name: &str) -> ProtonRuntime {
        ProtonRuntime {
            key: key.to_string(),
            name: name.to_string(),
            version: None,
            path: PathBuf::from("/tmp/proton"),
            steam_root: PathBuf::from("/tmp/steam"),
            kind: RuntimeKind::Proton,
            has_proton_script: true,
        }
    }

    fn settings() -> Settings {
        Settings::default()
    }

    #[test]
    fn la_base_de_recettes_est_valide_et_versionnee() {
        let db = RecipeDb::parse(RECIPES_JSON).unwrap();
        assert_eq!(db.version, 1);
        assert_eq!(recipes_version(), 1);
        let ids: Vec<&str> = db.recipes.iter().map(|r| r.recipe.id.as_str()).collect();
        for expected in [
            "missing_dll",
            "missing_vcrun",
            "missing_dotnet",
            "missing_physx",
            "vulkan",
            "dxvk",
            "vkd3d",
            "anticheat",
            "media_foundation",
            "corrupt_prefix",
            "permission",
            "disk_full",
        ] {
            assert!(ids.contains(&expected), "recette manquante : {expected}");
        }
        // Les huit catégories de la feuille de route sont couvertes.
        for category in [
            "dll",
            "runtime",
            "graphics",
            "anticheat",
            "media",
            "path",
            "prefix",
        ] {
            assert!(
                db.recipes.iter().any(|r| r.recipe.category == category),
                "catégorie sans recette : {category}"
            );
        }
        assert!(RecipeDb::parse(r#"{"version":1,"recipes":[{"id":"x","category":"dll","confidence":"high","patterns":["("],"fixes":[]}]}"#).is_err());
        assert!(RecipeDb::parse(r#"{"version":1,"recipes":[{"id":"x","category":"inconnue","confidence":"high","patterns":["a"],"fixes":[]}]}"#).is_err());
    }

    #[test]
    fn une_dll_manquante_donne_le_diagnostic_et_le_bon_correctif() {
        let log = "[quark] session\nwine: created the configuration directory\n\
                   err:module:import_dll Library d3dx9_43.dll (which is needed by L\"C:\\\\Game\\\\game.exe\") not found\n\
                   Application could not be started.\n";
        let diagnosis = analyze(log, false);
        assert_eq!(diagnosis.recipe_id, "missing_dll");
        assert_eq!(diagnosis.category, "dll");
        assert_eq!(diagnosis.confidence, Confidence::High);
        assert_eq!(diagnosis.dll.as_deref(), Some("d3dx9_43.dll"));
        assert!(
            diagnosis.excerpt.contains("d3dx9_43.dll"),
            "{}",
            diagnosis.excerpt
        );
        assert_eq!(diagnosis.line_number, 3);
        assert_eq!(diagnosis.recipe_version, 1);

        let root = std::env::temp_dir().join(format!("quark-crash-dll-{}", config::new_id()));
        let game = fake_game(&root.join("game"), &root.join("prefix"));
        let proposals = propose_fixes(&game, &settings(), &diagnosis, &[]);
        assert!(
            proposals.iter().any(|p| p.id == "winetricks:d3dx9"),
            "{proposals:?}"
        );
        // La DLL n'est pas dans le dossier du jeu : pas d'override proposé.
        assert!(
            !proposals
                .iter()
                .any(|p| matches!(p.action, FixAction::DllOverride { .. }))
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_dll_fournie_par_le_jeu_propose_un_override_applicable_et_annulable() {
        let root = std::env::temp_dir().join(format!("quark-crash-ovr-{}", config::new_id()));
        let game_dir = root.join("game");
        let mut game = fake_game(&game_dir, &root.join("prefix"));
        std::fs::write(game_dir.join("DINPUT8.dll"), b"MZ").unwrap();
        let log = "err:module:import_dll Library dinput8.dll (which is needed by L\"game.exe\") not found\n";
        let diagnosis = analyze(log, false);
        assert_eq!(diagnosis.recipe_id, "missing_dll");
        assert_eq!(diagnosis.dll.as_deref(), Some("dinput8.dll"));
        let mut library = Library::default();
        library.games.push(game.clone());
        let proposals = propose_fixes(&game, &settings(), &diagnosis, &[]);
        let override_fix = proposals
            .iter()
            .find(|p| matches!(p.action, FixAction::DllOverride { .. }))
            .expect("override proposé pour une DLL présente");
        assert_eq!(
            override_fix.action,
            FixAction::DllOverride {
                dll: "dinput8.dll".to_string()
            }
        );
        assert!(!override_fix.destructive);

        let (store, _) = temp_store("ovr");
        let record = apply_fix_in(
            &store,
            &mut library,
            &game.id,
            "crash-1",
            override_fix,
            1_000,
        )
        .unwrap();
        game = library.get(&game.id).unwrap().clone();
        let overrides = config::dll_overrides_from_env(&game.env);
        assert_eq!(overrides.len(), 1);
        assert_eq!(overrides[0].name, "dinput8.dll");
        assert!(overrides[0].native && overrides[0].builtin);
        assert_eq!(record.outcome, FixOutcome::Pending);

        // Une fois l'override posé, il n'est plus proposé.
        assert!(
            !propose_fixes(&game, &settings(), &diagnosis, &[])
                .iter()
                .any(|p| matches!(p.action, FixAction::DllOverride { .. }))
        );

        let undone = undo_fix_in(&store, &mut library, &game.id, &record.id, 1_100).unwrap();
        assert_eq!(undone.outcome, FixOutcome::Undone);
        assert!(library.get(&game.id).unwrap().env.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_runtime_absent_et_la_media_foundation_sont_reconnus() {
        let vc = analyze(
            "err:module:import_dll Library VCRUNTIME140.dll not found\n",
            false,
        );
        assert_eq!(vc.recipe_id, "missing_vcrun");
        assert_eq!(vc.category, "runtime");
        let base = std::env::temp_dir().join(format!("quark-crash-vc-{}", config::new_id()));
        let game = fake_game(&base.join("game"), &base.join("prefix"));
        let proposals = propose_fixes(&game, &settings(), &vc, &[]);
        assert!(proposals.iter().any(|p| matches!(&p.action, FixAction::Winetricks { verbs } if verbs == &vec!["vcrun2022".to_string()])), "{proposals:?}");

        let mf = analyze(
            "fixme:mfplat:MFStartup Media Foundation failed to initialize\n",
            false,
        );
        assert_eq!(mf.recipe_id, "media_foundation");
        assert_eq!(mf.category, "media");
        let proposals = propose_fixes(&game, &settings(), &mf, &[]);
        assert!(proposals.iter().any(|p| matches!(&p.action, FixAction::Winetricks { verbs } if verbs == &vec!["mf".to_string()])), "{proposals:?}");
        let _ = std::fs::remove_dir_all(&base);

        let dotnet = analyze(
            "err:module:import_dll Library mscoree.dll not found\n",
            false,
        );
        assert_eq!(dotnet.recipe_id, "missing_dotnet");
        let physx = analyze(
            "err:module:import_dll Library PhysXLoader.dll not found\n",
            false,
        );
        assert_eq!(physx.recipe_id, "missing_physx");
    }

    #[test]
    fn les_erreurs_graphiques_et_anticheat_sont_classees() {
        let root = std::env::temp_dir().join(format!("quark-crash-gfx-{}", config::new_id()));
        let game = fake_game(&root.join("game"), &root.join("prefix"));
        let runtimes = vec![
            runtime("ge-proton-10-4", "GE-Proton10-4"),
            runtime("proton-experimental", "Proton Experimental"),
        ];
        let mut chosen = game.clone();
        chosen.proton = ProtonMode::Runtime("proton-experimental".to_string());
        let settings = settings();

        let vk = analyze(
            "err: DXVK: vkCreateInstance: VK_ERROR_INCOMPATIBLE_DRIVER\n",
            false,
        );
        assert_eq!(vk.category, "graphics");
        assert!(matches!(vk.recipe_id.as_str(), "vulkan" | "dxvk"));
        let proposals = propose_fixes(&chosen, &settings, &vk, &runtimes);
        assert!(
            proposals.iter().any(|p| p.action
                == FixAction::SetEnv {
                    name: "PROTON_USE_WINED3D".into(),
                    value: "1".into()
                }),
            "{proposals:?}"
        );
        let proton = proposals
            .iter()
            .find(|p| matches!(p.action, FixAction::ChangeProton { .. }))
            .expect("changement de Proton");
        assert_eq!(
            proton.action,
            FixAction::ChangeProton {
                runtime: Some("ge-proton-10-4".to_string())
            }
        );

        let d3d12 = analyze("vkd3d: D3D12CreateDevice failed with E_FAIL\n", false);
        assert_eq!(d3d12.recipe_id, "vkd3d");
        let proton = propose_fixes(&chosen, &settings, &d3d12, &runtimes)
            .into_iter()
            .find(|p| matches!(p.action, FixAction::ChangeProton { .. }))
            .expect("changement de Proton");
        // Appliquer puis annuler restaure le runtime précédent.
        let mut library = Library::default();
        library.games.push(chosen.clone());
        let (store, _) = temp_store("proton");
        let record = apply_fix_in(&store, &mut library, &chosen.id, "c1", &proton, 500).unwrap();
        assert_eq!(
            library.get(&chosen.id).unwrap().proton,
            ProtonMode::Runtime("ge-proton-10-4".to_string())
        );
        undo_fix_in(&store, &mut library, &chosen.id, &record.id, 600).unwrap();
        assert_eq!(
            library.get(&chosen.id).unwrap().proton,
            ProtonMode::Runtime("proton-experimental".to_string())
        );

        let ac = analyze("BattlEye: BEDaisy initialization failed\n", false);
        assert_eq!(ac.recipe_id, "anticheat");
        assert_eq!(ac.category, "anticheat");

        let media = analyze(
            "err:module:import_dll Library mfplat.dll not found\n",
            false,
        );
        assert_eq!(media.recipe_id, "media_foundation");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_prefixe_corrompu_est_detecte_et_recreable_avec_sauvegarde() {
        let root = std::env::temp_dir().join(format!("quark-crash-pfx-{}", config::new_id()));
        let prefix = root.join("prefix");
        let game = fake_game(&root.join("game"), &prefix);
        // Préfixe Proton sans drive_c : structure cassée.
        let wine_prefix = prefix.join("pfx");
        std::fs::create_dir_all(&wine_prefix).unwrap();
        std::fs::write(wine_prefix.join("user.reg"), b"WINE REGISTRY").unwrap();
        assert!(prefix_broken(&game, &settings()));
        let diagnosis = analyze(
            "wine: failed to initialize\n",
            prefix_broken(&game, &settings()),
        );
        assert_eq!(diagnosis.recipe_id, "corrupt_prefix");
        assert_eq!(diagnosis.category, "prefix");
        let proposals = propose_fixes(&game, &settings(), &diagnosis, &[]);
        let repair = proposals
            .iter()
            .find(|p| matches!(p.action, FixAction::RepairPrefix))
            .expect("réparation");
        let recreate = proposals
            .iter()
            .find(|p| matches!(p.action, FixAction::RecreatePrefix))
            .expect("recréation");
        assert!(recreate.destructive);
        let mut library = Library::default();
        library.games.push(game.clone());
        let (store, _) = temp_store("pfx");

        // Réparer : les registres sont sauvegardés puis retirés.
        let fixed = apply_fix_in(&store, &mut library, &game.id, "c1", repair, 100).unwrap();
        assert!(!wine_prefix.join("user.reg").exists());
        undo_fix_in(&store, &mut library, &game.id, &fixed.id, 110).unwrap();
        assert_eq!(
            std::fs::read(wine_prefix.join("user.reg")).unwrap(),
            b"WINE REGISTRY"
        );

        // Recréer : le dossier est déplacé dans la sauvegarde puis restauré.
        std::fs::write(wine_prefix.join("user.reg"), b"WINE REGISTRY 2").unwrap();
        let fixed = apply_fix_in(&store, &mut library, &game.id, "c2", recreate, 200).unwrap();
        assert!(
            !prefix.exists(),
            "le préfixe est déplacé hors du chemin d'origine"
        );
        undo_fix_in(&store, &mut library, &game.id, &fixed.id, 210).unwrap();
        assert_eq!(
            std::fs::read(wine_prefix.join("user.reg")).unwrap(),
            b"WINE REGISTRY 2"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    fn sample_game() -> Game {
        let mut game = Game::new("Jeu", "/bin/true");
        game.id = "jeu-historique".to_string();
        game
    }

    #[test]
    fn l_historique_enregistre_les_crashs_et_le_resultat_des_correctifs() {
        let (store, root) = temp_store("hist");
        let game = sample_game();
        let settings = settings();
        let log = "err:module:import_dll Library d3dx9_43.dll (which is needed by L\"g.exe\") not found\n";
        let path = root.join("session.log");
        let base = SessionEnd {
            game: &game,
            settings: &settings,
            exit_code: Some(1),
            signal: None,
            secs: 5,
            stopped_by_user: false,
            log_text: log,
            log_path: &path,
            now: 10_000,
        };
        let crash = record_session_crash_in(&store, &base).expect("crash capturé");
        assert!(crash.abnormal());
        assert!(crash.opens_automatically());
        let history = load_history_in(&store, &game.id);
        assert_eq!(history.entries.len(), 1);
        assert_eq!(history.latest().unwrap().recipe_id, "missing_dll");

        // Un correctif en attente est soldé « pas aidé » par un nouveau crash…
        let mut library = Library::default();
        library.games.push(game.clone());
        let diagnosis = crash.diagnosis();
        let proposal = propose_fixes(&game, &settings, &diagnosis, &[])
            .into_iter()
            .find(|p| matches!(p.action, FixAction::Winetricks { .. }))
            .unwrap();
        // On enregistre le correctif sans lancer Winetricks : action neutre
        // équivalente pour l'historique.
        let mut history = load_history_in(&store, &game.id);
        history.fixes.push(FixRecord {
            id: "fix-1".to_string(),
            crash_id: crash.id.clone(),
            recipe_id: crash.recipe_id.clone(),
            applied_at: 10_100,
            undone_at: None,
            outcome: FixOutcome::Pending,
            action: proposal.action.clone(),
            undo: UndoAction::None,
        });
        save_history_in(&store, &game.id, &history).unwrap();
        let again = SessionEnd {
            now: 10_200,
            ..base
        };
        record_session_crash_in(&store, &again).unwrap();
        let history = load_history_in(&store, &game.id);
        assert_eq!(history.entries.len(), 2);
        assert_eq!(history.fixes[0].outcome, FixOutcome::NotHelped);
        assert_eq!(
            history.crash_outcome(&crash.id),
            Some(FixOutcome::NotHelped)
        );

        // … puis une session normale le solde « aidé ».
        let mut history = load_history_in(&store, &game.id);
        history.fixes.push(FixRecord {
            id: "fix-2".to_string(),
            crash_id: crash.id.clone(),
            recipe_id: crash.recipe_id.clone(),
            applied_at: 10_300,
            undone_at: None,
            outcome: FixOutcome::Pending,
            action: proposal.action.clone(),
            undo: UndoAction::None,
        });
        save_history_in(&store, &game.id, &history).unwrap();
        // Le correctif fix-2 a été appliqué avant le début de cette session
        // (11 000 − 600 = 10 400) : il est soldé « aidé ».
        let normal = SessionEnd {
            exit_code: Some(0),
            secs: 600,
            now: 11_000,
            ..base
        };
        assert!(record_session_crash_in(&store, &normal).is_none());
        let history = load_history_in(&store, &game.id);
        assert_eq!(
            history
                .fixes
                .iter()
                .find(|f| f.id == "fix-2")
                .unwrap()
                .outcome,
            FixOutcome::Helped
        );
        assert_eq!(history.crash_outcome(&crash.id), Some(FixOutcome::Helped));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_sortie_rapide_ou_arretee_est_traitee_comme_prevue() {
        let (store, root) = temp_store("fast");
        let game = sample_game();
        let settings = settings();
        let path = root.join("session.log");

        // Arrêt demandé par l'utilisateur : rien n'est enregistré.
        let stopped = SessionEnd {
            game: &game,
            settings: &settings,
            exit_code: Some(143),
            signal: None,
            secs: 3,
            stopped_by_user: true,
            log_text: "",
            log_path: &path,
            now: 1_000,
        };
        assert!(record_session_crash_in(&store, &stopped).is_none());
        assert!(load_history_in(&store, &game.id).entries.is_empty());

        // Sortie rapide propre sans motif : enregistrée en confiance faible,
        // sans ouverture automatique.
        let fast = SessionEnd {
            stopped_by_user: false,
            exit_code: Some(0),
            secs: 4,
            ..stopped
        };
        let record = record_session_crash_in(&store, &fast).expect("sortie rapide capturée");
        assert_eq!(record.recipe_id, "unknown");
        assert_eq!(record.confidence, "low");
        assert!(!record.opens_automatically());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn le_diagnostic_inconnu_propose_un_journal_proton_et_un_autre_proton() {
        let log = "some random line\nerr: unknown fatal error 0xdeadbeef\n";
        let diagnosis = analyze(log, false);
        assert_eq!(diagnosis.recipe_id, "unknown");
        assert_eq!(diagnosis.confidence, Confidence::Low);
        assert!(
            diagnosis.excerpt.contains("unknown fatal error"),
            "{}",
            diagnosis.excerpt
        );
        assert_eq!(diagnosis.advice, vec!["unknownCrash".to_string()]);
        let root = std::env::temp_dir().join(format!("quark-crash-unk-{}", config::new_id()));
        let game = fake_game(&root.join("game"), &root.join("prefix"));
        let runtimes = vec![runtime("ge-proton-10-4", "GE-Proton10-4")];
        let proposals = propose_fixes(&game, &settings(), &diagnosis, &runtimes);
        assert!(proposals.iter().any(|p| p.action
            == FixAction::SetEnv {
                name: "PROTON_LOG".into(),
                value: "1".into()
            }));
        assert!(proposals.iter().any(|p| p.action
            == FixAction::ChangeProton {
                runtime: Some("ge-proton-10-4".into())
            }));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn les_secrets_sont_masques_dans_l_extrait() {
        let log = "err:module:import_dll Library foo.dll not found -AUTH_PASSWORD=secret123\n";
        let diagnosis = analyze(log, false);
        assert!(
            !diagnosis.excerpt.contains("secret123"),
            "{}",
            diagnosis.excerpt
        );
        assert!(
            diagnosis.excerpt.contains("-AUTH_PASSWORD=***"),
            "{}",
            diagnosis.excerpt
        );
        assert!(diagnosis.excerpt.chars().count() <= EXCERPT_MAX_CHARS);
    }

    #[test]
    fn les_chemins_et_la_place_disque_sont_diagnostiques() {
        let disk = analyze("write: No space left on device\n", false);
        assert_eq!(disk.recipe_id, "disk_full");
        assert_eq!(disk.category, "path");
        assert!(disk.advice.contains(&"diskFull".to_string()));
        let perm = analyze("wine: Permission denied opening drive_c\n", false);
        assert_eq!(perm.recipe_id, "permission");
        assert_eq!(perm.confidence, Confidence::Medium);
        let path = analyze("The system cannot find the path specified.\n", false);
        assert_eq!(path.recipe_id, "bad_path");
    }

    #[test]
    fn l_analyse_manuelle_deduplique_le_meme_journal() {
        let (store, root) = temp_store("manual");
        let mut game = sample_game();
        game.id = format!("manuel-{}", config::new_id());
        // Le journal est lu dans le dossier de données réel : on teste la
        // déduplication via un fichier temporaire placé au bon endroit puis
        // nettoyé aussitôt.
        let log_path = config::session_log(&game.id);
        std::fs::create_dir_all(log_path.parent().unwrap()).unwrap();
        std::fs::write(
            &log_path,
            "err:module:import_dll Library d3dx9_42.dll not found\n",
        )
        .unwrap();
        let first = analyze_last_log_in(&store, &game, &settings(), 42).unwrap();
        let second = analyze_last_log_in(&store, &game, &settings(), 43).unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(first.recipe_id, "missing_dll");
        let _ = std::fs::remove_file(&log_path);
        let _ = std::fs::remove_dir_all(config::log_dir(&game.id));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_journal_wine_realiste_donne_la_dll_manquante() {
        let root = std::env::temp_dir().join(format!("quark-crash-dll-{}", config::new_id()));
        let game = fake_game(&root.join("game"), &root.join("prefix"));
        let log = "err:module:import_dll Library d3dx9_43.dll (which is needed by L\"C:\\\\game\\\\game.exe\") not found\n\
err:module:attach_process_dlls \"game.exe\" failed to initialize, aborting\n\
err:module:LdrInitializeThunk Main exe initialization for L\"C:\\\\game\\\\game.exe\" failed, status c0000135\n";
        let diagnosis = analyze(log, false);
        assert_eq!(diagnosis.recipe_id, "missing_dll");
        assert_eq!(diagnosis.category, "dll");
        assert_eq!(diagnosis.dll.as_deref(), Some("d3dx9_43.dll"));
        assert_eq!(diagnosis.confidence, Confidence::High);
        assert!(diagnosis.excerpt.contains("d3dx9_43.dll"));
        let proposals = propose_fixes(&game, &settings(), &diagnosis, &[]);
        assert!(
            proposals.iter().any(|p| matches!(&p.action, FixAction::Winetricks { verbs } if verbs == &vec!["d3dx9".to_string()])),
            "{proposals:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_code_de_sortie_inconnu_sans_signal_n_est_pas_un_crash() {
        let (store, root) = temp_store("unknown-code");
        let game = sample_game();
        let settings = settings();
        let path = root.join("session.log");
        let end = SessionEnd {
            game: &game,
            settings: &settings,
            exit_code: None,
            signal: None,
            secs: 120,
            stopped_by_user: false,
            log_text: "tout va bien\n",
            log_path: &path,
            now: 100,
        };
        assert!(record_session_crash_in(&store, &end).is_none());
        let record = CrashRecord {
            id: "c".into(),
            game_id: game.id.clone(),
            at: 1,
            exit_code: None,
            signal: None,
            secs: 0,
            stopped_by_user: false,
            recipe_id: "unknown".into(),
            category: "unknown".into(),
            confidence: "low".into(),
            excerpt: String::new(),
            line_number: 0,
            dll: None,
            log_path: String::new(),
        };
        assert!(!record.abnormal());
        assert!(!record.opens_automatically());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn recreer_un_prefixe_refuse_un_dossier_qui_contient_le_jeu() {
        let root = std::env::temp_dir().join(format!("quark-crash-guard-{}", config::new_id()));
        let game_dir = root.join("game");
        // Préfixe mal configuré sur le dossier du jeu : refusé.
        let game = fake_game(&game_dir, &game_dir);
        let diagnosis = analyze("wine: failed to initialize\n", true);
        let proposal = propose_fixes(&game, &settings(), &diagnosis, &[])
            .into_iter()
            .find(|p| matches!(p.action, FixAction::RecreatePrefix))
            .expect("recréation");
        let mut library = Library::default();
        library.games.push(game.clone());
        let (store, store_root) = temp_store("guard");
        let error = apply_fix_in(&store, &mut library, &game.id, "c9", &proposal, 1).unwrap_err();
        assert!(error.contains("contient le jeu"), "{error}");
        assert!(game_dir.join("game.exe").is_file());

        // Un dossier ordinaire sans marqueur Wine est refusé aussi.
        let plain = root.join("ordinaire");
        std::fs::create_dir_all(&plain).unwrap();
        std::fs::write(plain.join("notes.txt"), b"x").unwrap();
        let mut other = fake_game(&root.join("autre"), &plain);
        other.id = "autre-jeu".into();
        library.games.push(other.clone());
        let error = apply_fix_in(&store, &mut library, &other.id, "c10", &proposal, 2).unwrap_err();
        assert!(error.contains("préfixe Wine"), "{error}");
        assert!(plain.join("notes.txt").is_file());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&store_root);
    }

    #[test]
    fn les_mentions_sans_contexte_d_erreur_ne_donnent_pas_de_diagnostic_high() {
        let log = "info: chargement de mscoree.dll\nBattlEye actif\nvulkan-1.dll chargé\nmfplat.dll présent\n";
        let benign = analyze(log, false);
        assert_eq!(benign.recipe_id, "unknown");
        assert_eq!(benign.confidence, Confidence::Low);
        // Avec un vrai contexte d'erreur, les mêmes mentions diagnostiquent.
        let real = analyze(
            "err:module:import_dll Library mscoree.dll not found\n",
            false,
        );
        assert_eq!(real.recipe_id, "missing_dotnet");
        assert_eq!(real.confidence, Confidence::High);
        let ac = analyze("BattlEye: BEDaisy initialization failed\n", false);
        assert_eq!(ac.recipe_id, "anticheat");
    }

    #[test]
    fn le_match_retenu_est_la_derniere_occurrence() {
        let log = "err:module:import_dll Library d3dx9_42.dll not found\n\
                   ligne intermédiaire\n\
                   err:module:import_dll Library d3dx9_43.dll (which is needed by L\"g.exe\") not found\n";
        let diagnosis = analyze(log, false);
        assert_eq!(diagnosis.recipe_id, "missing_dll");
        assert_eq!(diagnosis.line_number, 3);
        assert_eq!(diagnosis.dll.as_deref(), Some("d3dx9_43.dll"));
        assert!(
            diagnosis.excerpt.contains("d3dx9_43.dll"),
            "{}",
            diagnosis.excerpt
        );
    }

    #[test]
    fn une_sortie_rapide_propre_ne_solde_pas_les_correctifs() {
        let (store, root) = temp_store("fast-launcher");
        let game = sample_game();
        let settings = settings();
        let path = root.join("session.log");
        let mut history = load_history_in(&store, &game.id);
        history.fixes.push(FixRecord {
            id: "fix-avant".to_string(),
            crash_id: "c".to_string(),
            recipe_id: "missing_dll".to_string(),
            applied_at: 1_000,
            undone_at: None,
            outcome: FixOutcome::Pending,
            action: FixAction::SetEnv {
                name: "PROTON_LOG".into(),
                value: "1".into(),
            },
            undo: UndoAction::None,
        });
        save_history_in(&store, &game.id, &history).unwrap();
        let end = SessionEnd {
            game: &game,
            settings: &settings,
            exit_code: Some(0),
            signal: None,
            secs: 4,
            stopped_by_user: false,
            log_text: "err:module:import_dll Library d3dx9_43.dll not found\n",
            log_path: &path,
            now: 2_000,
        };
        let record = record_session_crash_in(&store, &end).expect("sortie rapide enregistrée");
        assert_eq!(record.recipe_id, "missing_dll");
        // Sortie propre rapide : le diagnostic reste indicatif et le correctif
        // en attente n'est pas soldé « pas aidé ».
        let history = load_history_in(&store, &game.id);
        assert_eq!(history.fixes[0].outcome, FixOutcome::Pending);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn seuls_les_correctifs_anterieurs_a_la_session_sont_soldes() {
        let (store, root) = temp_store("session-start");
        let game = sample_game();
        let settings = settings();
        let path = root.join("session.log");
        let pending = |id: &str, applied_at: i64| FixRecord {
            id: id.to_string(),
            crash_id: "c".to_string(),
            recipe_id: "missing_dll".to_string(),
            applied_at,
            undone_at: None,
            outcome: FixOutcome::Pending,
            action: FixAction::SetEnv {
                name: "PROTON_LOG".into(),
                value: "1".into(),
            },
            undo: UndoAction::None,
        };
        let mut history = load_history_in(&store, &game.id);
        history.fixes.push(pending("avant-session", 18_000));
        history.fixes.push(pending("pendant-session", 19_500));
        save_history_in(&store, &game.id, &history).unwrap();
        // Session normale : 20 000 − 600 = début à 19 400.
        let normal = SessionEnd {
            game: &game,
            settings: &settings,
            exit_code: Some(0),
            signal: None,
            secs: 600,
            stopped_by_user: false,
            log_text: "",
            log_path: &path,
            now: 20_000,
        };
        assert!(record_session_crash_in(&store, &normal).is_none());
        let history = load_history_in(&store, &game.id);
        assert_eq!(history.fixes[0].outcome, FixOutcome::Helped);
        assert_eq!(history.fixes[1].outcome, FixOutcome::Pending);

        // Crash : un correctif posé pendant la partie reste en attente aussi.
        let mut history = load_history_in(&store, &game.id);
        history.fixes.push(pending("avant-crash", 25_000));
        history.fixes.push(pending("pendant-crash", 29_995));
        save_history_in(&store, &game.id, &history).unwrap();
        let crash = SessionEnd {
            exit_code: Some(1),
            secs: 10,
            now: 30_000,
            log_text: "",
            ..normal
        };
        record_session_crash_in(&store, &crash).unwrap();
        let history = load_history_in(&store, &game.id);
        assert_eq!(history.fixes[2].outcome, FixOutcome::NotHelped);
        assert_eq!(history.fixes[3].outcome, FixOutcome::Pending);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn le_journal_est_lu_en_entier_borne_meme_s_il_est_tres_gros() {
        use std::io::{Seek as _, SeekFrom, Write as _};
        let (_, root) = temp_store("biglog");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("session.log");
        let mut file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_LOG_BYTES + 4096).unwrap();
        file.seek(SeekFrom::Start(MAX_LOG_BYTES + 4096 - 6))
            .unwrap();
        file.write_all(b"MARQUE").unwrap();
        let text = read_log_text(&path).unwrap();
        assert_eq!(text.len() as u64, MAX_LOG_BYTES);
        assert!(text.ends_with("MARQUE"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_historique_trop_gros_ou_lien_n_est_pas_charge() {
        let (store, root) = temp_store("bighist");
        let game = sample_game();
        let mut history = CrashHistory::default();
        history.entries.push(CrashRecord {
            id: "c1".into(),
            game_id: game.id.clone(),
            at: 1,
            exit_code: Some(1),
            signal: None,
            secs: 1,
            stopped_by_user: false,
            recipe_id: "unknown".into(),
            category: "unknown".into(),
            confidence: "low".into(),
            excerpt: String::new(),
            line_number: 0,
            dll: None,
            log_path: String::new(),
        });
        save_history_in(&store, &game.id, &history).unwrap();
        let path = history_path_in(&store, &game.id);
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(MAX_HISTORY_BYTES + 1).unwrap();
        assert!(load_history_in(&store, &game.id).entries.is_empty());
        // Un lien symbolique vers un historique valide n'est pas suivi.
        let _ = std::fs::remove_file(&path);
        let real = root.join("ailleurs.json");
        save_history_in(&store, &game.id, &history).unwrap();
        std::fs::rename(&path, &real).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, &path).unwrap();
        assert!(load_history_in(&store, &game.id).entries.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn l_historique_refuse_des_chemins_hors_perimetre_et_les_liens() {
        let root =
            std::env::temp_dir().join(format!("quark-crash-undo-guard-{}", config::new_id()));
        let game_dir = root.join("game");
        let prefix = root.join("prefix");
        let game = fake_game(&game_dir, &prefix);
        let wine = prefix.join("pfx");
        std::fs::create_dir_all(wine.join("drive_c")).unwrap();
        let mut library = Library::default();
        library.games.push(game.clone());
        let (store, store_root) = temp_store("undo-guard");
        // Préfixe hors du chemin attendu par le jeu.
        let outside = root.join("ailleurs");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("user.reg"), b"secret").unwrap();
        let backup_ok = store
            .backup_root
            .join(format!("{}-fix-1", safe_file_stem(&game.id)));
        std::fs::create_dir_all(&backup_ok).unwrap();
        std::fs::write(backup_ok.join("user.reg"), b"sauvegarde").unwrap();
        let mut history = CrashHistory::default();
        history.fixes.push(FixRecord {
            id: "fix-1".into(),
            crash_id: "c".into(),
            recipe_id: "corrupt_prefix".into(),
            applied_at: 1,
            undone_at: None,
            outcome: FixOutcome::Pending,
            action: FixAction::RepairPrefix,
            undo: UndoAction::RestoreRegistry {
                prefix: outside.display().to_string(),
                backup_dir: backup_ok.display().to_string(),
            },
        });
        save_history_in(&store, &game.id, &history).unwrap();
        let error = undo_fix_in(&store, &mut library, &game.id, "fix-1", 2).unwrap_err();
        assert!(error.contains("inattendu"), "{error}");
        assert!(!wine.join("user.reg").exists());
        // Sauvegarde hors du dossier des sauvegardes.
        let mut history = CrashHistory::default();
        history.fixes.push(FixRecord {
            id: "fix-2".into(),
            crash_id: "c".into(),
            recipe_id: "corrupt_prefix".into(),
            applied_at: 1,
            undone_at: None,
            outcome: FixOutcome::Pending,
            action: FixAction::RepairPrefix,
            undo: UndoAction::RestoreRegistry {
                prefix: wine.display().to_string(),
                backup_dir: outside.display().to_string(),
            },
        });
        save_history_in(&store, &game.id, &history).unwrap();
        let error = undo_fix_in(&store, &mut library, &game.id, "fix-2", 3).unwrap_err();
        assert!(
            error.contains("prévu") || error.contains("ordinaire"),
            "{error}"
        );
        assert!(!wine.join("user.reg").exists());
        // Lien symbolique dans la sauvegarde : jamais suivi à la copie.
        let link_dir = store
            .backup_root
            .join(format!("{}-fix-3", safe_file_stem(&game.id)));
        std::fs::create_dir_all(&link_dir).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.join("user.reg"), link_dir.join("user.reg")).unwrap();
        let mut history = CrashHistory::default();
        history.fixes.push(FixRecord {
            id: "fix-3".into(),
            crash_id: "c".into(),
            recipe_id: "corrupt_prefix".into(),
            applied_at: 1,
            undone_at: None,
            outcome: FixOutcome::Pending,
            action: FixAction::RepairPrefix,
            undo: UndoAction::RestoreRegistry {
                prefix: wine.display().to_string(),
                backup_dir: link_dir.display().to_string(),
            },
        });
        save_history_in(&store, &game.id, &history).unwrap();
        undo_fix_in(&store, &mut library, &game.id, "fix-3", 4).unwrap();
        assert!(!wine.join("user.reg").exists());
        assert_eq!(std::fs::read(outside.join("user.reg")).unwrap(), b"secret");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&store_root);
    }

    #[test]
    fn un_echec_d_historique_annule_le_correctif_avant_mutation() {
        let root = std::env::temp_dir().join(format!("quark-crash-persist-{}", config::new_id()));
        let game_dir = root.join("game");
        let prefix = root.join("prefix");
        let game = fake_game(&game_dir, &prefix);
        let wine = prefix.join("pfx");
        std::fs::create_dir_all(wine.join("drive_c")).unwrap();
        std::fs::write(wine.join("user.reg"), b"REGISTRE").unwrap();
        let mut library = Library::default();
        library.games.push(game.clone());
        let (store, store_root) = temp_store("persist");
        // Le dossier d'historique est un fichier : toute écriture échoue.
        std::fs::create_dir_all(&store_root).unwrap();
        std::fs::write(&store.history_root, b"bloque").unwrap();
        let proposal = FixProposal {
            id: "env".into(),
            action: FixAction::SetEnv {
                name: "PROTON_LOG".into(),
                value: "1".into(),
            },
            destructive: false,
        };
        let error = apply_fix_in(&store, &mut library, &game.id, "c", &proposal, 1).unwrap_err();
        assert!(error.contains("Historique non enregistré"), "{error}");
        assert!(library.get(&game.id).unwrap().env.is_empty());
        let repair = FixProposal {
            id: "repair".into(),
            action: FixAction::RepairPrefix,
            destructive: false,
        };
        let error = apply_fix_in(&store, &mut library, &game.id, "c", &repair, 2).unwrap_err();
        assert!(error.contains("Historique non enregistré"), "{error}");
        assert_eq!(std::fs::read(wine.join("user.reg")).unwrap(), b"REGISTRE");
        // La sauvegarde créée pour l'occasion a été retirée.
        let leftovers = std::fs::read_dir(&store.backup_root)
            .map(|entries| entries.count())
            .unwrap_or(0);
        assert_eq!(leftovers, 0);
        let _ = std::fs::remove_dir_all(&store_root);
        let _ = std::fs::remove_file(&store.history_root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reparer_et_winetricks_refusent_liens_et_dossiers_non_prefixes() {
        let root = std::env::temp_dir().join(format!("quark-crash-guards2-{}", config::new_id()));
        let game_dir = root.join("game");
        let prefix = root.join("prefix");
        let game = fake_game(&game_dir, &prefix);
        let mut library = Library::default();
        library.games.push(game.clone());
        let (store, store_root) = temp_store("guards2");
        std::fs::create_dir_all(prefix.join("pfx").join("drive_c")).unwrap();
        // Registre symbolique dans le préfixe : réparation refusée.
        let outside = root.join("ailleurs.reg");
        std::fs::write(&outside, b"hors prefixe").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, prefix.join("pfx").join("user.reg")).unwrap();
        let repair = FixProposal {
            id: "repair".into(),
            action: FixAction::RepairPrefix,
            destructive: false,
        };
        let error = apply_fix_in(&store, &mut library, &game.id, "c", &repair, 1).unwrap_err();
        assert!(error.contains("Lien symbolique"), "{error}");
        assert_eq!(std::fs::read(&outside).unwrap(), b"hors prefixe");
        std::fs::remove_file(prefix.join("pfx").join("user.reg")).unwrap();
        // Préfixe Wine pointé sur un dossier ordinaire sans pfx : Winetricks
        // refuse comme RecreatePrefix.
        let plain = root.join("ordinaire");
        std::fs::create_dir_all(plain.join("drive_c")).unwrap();
        let mut other = fake_game(&root.join("autre"), &plain);
        other.id = "autre-winetricks".into();
        library.games.push(other.clone());
        let winetricks = FixProposal {
            id: "wt".into(),
            action: FixAction::Winetricks {
                verbs: vec!["vcrun2022".into()],
            },
            destructive: false,
        };
        let error = apply_fix_in(&store, &mut library, &other.id, "c", &winetricks, 2).unwrap_err();
        assert!(error.contains("Préfixe"), "{error}");
        assert!(plain.join("notes.txt").exists() || plain.is_dir());
        // Lien symbolique à la place du dossier pfx : refusé aussi.
        let linked_root = root.join("lie-pfx");
        std::fs::create_dir_all(&linked_root).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(plain, linked_root.join("pfx")).unwrap();
        let mut linked = fake_game(&root.join("jeu-lie"), &linked_root);
        linked.id = "jeu-lie".into();
        library.games.push(linked.clone());
        let error =
            apply_fix_in(&store, &mut library, &linked.id, "c", &winetricks, 3).unwrap_err();
        assert!(error.contains("Lien symbolique"), "{error}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&store_root);
    }

    #[test]
    fn les_sauvegardes_des_correctifs_tronques_sont_supprimees() {
        let (store, root) = temp_store("trim");
        let game = sample_game();
        let mut history = CrashHistory::default();
        // Une sauvegarde hors du dossier des sauvegardes n'est jamais touchée.
        let outside = root.join("hors-sauvegardes");
        std::fs::create_dir_all(&outside).unwrap();
        history.fixes.push(FixRecord {
            id: "fix-hors".into(),
            crash_id: "c".into(),
            recipe_id: "corrupt_prefix".into(),
            applied_at: 0,
            undone_at: None,
            outcome: FixOutcome::Pending,
            action: FixAction::RepairPrefix,
            undo: UndoAction::RestoreRegistry {
                prefix: "/tmp/pfx".into(),
                backup_dir: outside.display().to_string(),
            },
        });
        for index in 0..=MAX_FIXES {
            let fix_id = format!("fix-{index:03}");
            let backup = store
                .backup_root
                .join(format!("{}-{fix_id}", safe_file_stem(&game.id)));
            std::fs::create_dir_all(&backup).unwrap();
            std::fs::write(backup.join("user.reg"), b"x").unwrap();
            history.fixes.push(FixRecord {
                id: fix_id,
                crash_id: "c".into(),
                recipe_id: "corrupt_prefix".into(),
                applied_at: index as i64 + 1,
                undone_at: None,
                outcome: FixOutcome::Pending,
                action: FixAction::RepairPrefix,
                undo: UndoAction::RestoreRegistry {
                    prefix: "/tmp/pfx".into(),
                    backup_dir: backup.display().to_string(),
                },
            });
        }
        // MAX_FIXES + 2 entrées : les deux plus anciennes sont retirées.
        trim_history(&store, &mut history);
        assert_eq!(history.fixes.len(), MAX_FIXES);
        assert!(outside.is_dir(), "une sauvegarde hors périmètre reste");
        let oldest = store
            .backup_root
            .join(format!("{}-fix-000", safe_file_stem(&game.id)));
        let kept = store
            .backup_root
            .join(format!("{}-fix-001", safe_file_stem(&game.id)));
        let newest = store
            .backup_root
            .join(format!("{}-fix-{MAX_FIXES:03}", safe_file_stem(&game.id)));
        assert!(
            !oldest.exists(),
            "la sauvegarde du correctif tronqué est retirée"
        );
        assert!(kept.is_dir());
        assert!(newest.is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_modification_concurrente_survit_a_un_correctif_en_arriere_plan() {
        let root = std::env::temp_dir().join(format!("quark-crash-race-{}", config::new_id()));
        let game = fake_game(&root.join("game"), &root.join("prefix"));
        let mut library = Library::default();
        library.games.push(game.clone());
        let mut snapshot = library.clone();
        let (store, store_root) = temp_store("race");
        let proposal = FixProposal {
            id: "env".into(),
            action: FixAction::SetEnv {
                name: "PROTON_LOG".into(),
                value: "1".into(),
            },
            destructive: false,
        };
        let record = apply_fix_in(&store, &mut snapshot, &game.id, "c", &proposal, 1).unwrap();
        // Modifications concurrentes sur la fiche courante pendant le job, y
        // compris une autre variable d'environnement et le runtime Proton.
        let current = library.get_mut(&game.id).unwrap();
        current.notes = "modifié pendant le correctif".into();
        current.favorite = true;
        current.env.push(config::EnvVar::new("AUTRE_VARIABLE", "x"));
        current.proton = ProtonMode::Runtime("choisi-pendant-le-job".into());
        let updated = snapshot.get(&game.id).unwrap().clone();
        merge_fix_result(&mut library, &game.id, &updated, &record);
        let current = library.get(&game.id).unwrap();
        assert_eq!(current.notes, "modifié pendant le correctif");
        assert!(current.favorite);
        assert_eq!(env_value(&current.env, "PROTON_LOG").as_deref(), Some("1"));
        assert_eq!(
            env_value(&current.env, "AUTRE_VARIABLE").as_deref(),
            Some("x")
        );
        assert_eq!(
            current.proton,
            ProtonMode::Runtime("choisi-pendant-le-job".into())
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&store_root);
    }

    #[test]
    fn un_correctif_de_prefixe_ne_touche_pas_aux_champs_et_l_annulation_restaure_sa_seule_variable()
    {
        let root = std::env::temp_dir().join(format!("quark-crash-merge-{}", config::new_id()));
        let game = fake_game(&root.join("game"), &root.join("prefix"));
        let mut library = Library::default();
        let mut current = game.clone();
        current.env = vec![
            config::EnvVar::new("PROTON_LOG", "1"),
            config::EnvVar::new("AUTRE_VARIABLE", "2"),
        ];
        current.proton = ProtonMode::Runtime("runtime-courant".into());
        library.games.push(current);

        // Correctif de préfixe : l'instantané du job est ignoré pour env/proton.
        let winetricks = FixRecord {
            id: "fix-win".into(),
            crash_id: "c".into(),
            recipe_id: "missing_vcrun".into(),
            applied_at: 1,
            undone_at: None,
            outcome: FixOutcome::Pending,
            action: FixAction::Winetricks {
                verbs: vec!["vcrun2022".into()],
            },
            undo: UndoAction::RestoreRegistry {
                prefix: "/tmp/pfx".into(),
                backup_dir: "/tmp/backup".into(),
            },
        };
        let mut stale = game.clone();
        stale.env = vec![config::EnvVar::new("ANCIENNE", "1")];
        stale.proton = ProtonMode::Runtime("runtime-ancien".into());
        merge_fix_result(&mut library, &game.id, &stale, &winetricks);
        let merged = library.get(&game.id).unwrap();
        assert_eq!(env_value(&merged.env, "PROTON_LOG").as_deref(), Some("1"));
        assert_eq!(
            env_value(&merged.env, "AUTRE_VARIABLE").as_deref(),
            Some("2")
        );
        assert_eq!(env_value(&merged.env, "ANCIENNE"), None);
        assert_eq!(merged.proton, ProtonMode::Runtime("runtime-courant".into()));

        // Annulation d'un SetEnv : seule PROTON_LOG revient à sa valeur d'avant,
        // l'autre variable modifiée pendant le job est conservée.
        let undone = FixRecord {
            outcome: FixOutcome::Undone,
            action: FixAction::SetEnv {
                name: "PROTON_LOG".into(),
                value: "1".into(),
            },
            undo: UndoAction::RestoreEnv {
                previous: vec![config::EnvVar::new("PROTON_LOG", "0")],
            },
            ..winetricks
        };
        merge_fix_result(&mut library, &game.id, &stale, &undone);
        let merged = library.get(&game.id).unwrap();
        assert_eq!(env_value(&merged.env, "PROTON_LOG").as_deref(), Some("0"));
        assert_eq!(
            env_value(&merged.env, "AUTRE_VARIABLE").as_deref(),
            Some("2")
        );
        assert_eq!(merged.proton, ProtonMode::Runtime("runtime-courant".into()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn la_modale_crash_ne_s_ouvre_que_pour_une_sortie_anormale() {
        let mut record = CrashRecord {
            id: "c".into(),
            game_id: "g".into(),
            at: 1,
            exit_code: Some(0),
            signal: None,
            secs: 5,
            stopped_by_user: false,
            recipe_id: "missing_dll".into(),
            category: "dll".into(),
            confidence: "high".into(),
            excerpt: String::new(),
            line_number: 0,
            dll: Some("d3dx9_43.dll".into()),
            log_path: String::new(),
        };
        assert!(
            !record.opens_automatically(),
            "une sortie propre avec cause connue n'ouvre pas la modale"
        );
        record.exit_code = Some(1);
        assert!(record.opens_automatically());
        record.exit_code = None;
        record.signal = Some(11);
        assert!(record.opens_automatically());
    }

    #[test]
    fn un_historique_corrompu_n_est_jamais_ecrase() {
        let (store, root) = temp_store("corrupt");
        let game = sample_game();
        std::fs::create_dir_all(&store.history_root).unwrap();
        let path = history_path_in(&store, &game.id);
        std::fs::write(&path, b"{ pas du json").unwrap();
        let error = save_history_in(&store, &game.id, &CrashHistory::default()).unwrap_err();
        assert!(
            error.contains("corrompu") || error.contains("pas réécrit"),
            "{error}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"{ pas du json");
        // Une fin de session ne l'écrase pas non plus.
        let settings = settings();
        let log = root.join("session.log");
        let end = SessionEnd {
            game: &game,
            settings: &settings,
            exit_code: Some(1),
            signal: None,
            secs: 120,
            stopped_by_user: false,
            log_text: "err:module:import_dll Library d3dx9_43.dll not found\n",
            log_path: &log,
            now: 1_000,
        };
        assert!(record_session_crash_in(&store, &end).is_some());
        assert_eq!(std::fs::read(&path).unwrap(), b"{ pas du json");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn la_troncature_de_l_historique_a_lieu_apres_persistance() {
        let root =
            std::env::temp_dir().join(format!("quark-crash-trim-order-{}", config::new_id()));
        let game = fake_game(&root.join("game"), &root.join("prefix"));
        let mut library = Library::default();
        library.games.push(game.clone());
        let (store, store_root) = temp_store("trim-order");
        let mut history = CrashHistory::default();
        for index in 0..MAX_FIXES {
            let fix_id = format!("fix-{index:03}");
            let backup = store
                .backup_root
                .join(format!("{}-{fix_id}", safe_file_stem(&game.id)));
            std::fs::create_dir_all(&backup).unwrap();
            std::fs::write(backup.join("user.reg"), b"x").unwrap();
            history.fixes.push(FixRecord {
                id: fix_id,
                crash_id: "c".into(),
                recipe_id: "corrupt_prefix".into(),
                applied_at: index as i64 + 1,
                undone_at: None,
                outcome: FixOutcome::Pending,
                action: FixAction::RepairPrefix,
                undo: UndoAction::RestoreRegistry {
                    prefix: "/tmp/pfx".into(),
                    backup_dir: backup.display().to_string(),
                },
            });
        }
        save_history_in(&store, &game.id, &history).unwrap();
        let proposal = FixProposal {
            id: "env".into(),
            action: FixAction::SetEnv {
                name: "PROTON_LOG".into(),
                value: "1".into(),
            },
            destructive: false,
        };
        // Écriture impossible : rien n'est tronqué, aucune sauvegarde n'est supprimée.
        FAIL_HISTORY_SAVE.with(|flag| flag.set(true));
        assert!(apply_fix_in(&store, &mut library, &game.id, "c", &proposal, 500).is_err());
        FAIL_HISTORY_SAVE.with(|flag| flag.set(false));
        assert_eq!(load_history_in(&store, &game.id).fixes.len(), MAX_FIXES);
        for index in 0..MAX_FIXES {
            let backup = store
                .backup_root
                .join(format!("{}-fix-{index:03}", safe_file_stem(&game.id)));
            assert!(backup.is_dir(), "sauvegarde perdue : {}", backup.display());
        }
        // Écriture réussie : l'ancien correctif est tronqué et sa sauvegarde
        // n'est supprimée qu'après l'enregistrement.
        apply_fix_in(&store, &mut library, &game.id, "c", &proposal, 501).unwrap();
        let saved = load_history_in(&store, &game.id);
        assert_eq!(saved.fixes.len(), MAX_FIXES);
        assert!(saved.fixes.iter().any(|fix| fix.action == proposal.action));
        assert!(!saved.fixes.iter().any(|fix| fix.id == "fix-000"));
        assert!(
            !store
                .backup_root
                .join(format!("{}-fix-000", safe_file_stem(&game.id)))
                .exists()
        );
        assert!(
            store
                .backup_root
                .join(format!("{}-fix-001", safe_file_stem(&game.id)))
                .is_dir()
        );
        let _ = std::fs::remove_dir_all(&store_root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_analyse_manuelle_ne_supprime_aucune_sauvegarde_si_l_ecriture_echoue() {
        let (store, store_root) = temp_store("manual-trim");
        let mut game = sample_game();
        game.id = format!("manuel-{}", config::new_id());
        let mut history = CrashHistory::default();
        let seeded = MAX_FIXES + 2;
        for index in 0..seeded {
            let fix_id = format!("fix-{index:03}");
            let backup = store
                .backup_root
                .join(format!("{}-{fix_id}", safe_file_stem(&game.id)));
            std::fs::create_dir_all(&backup).unwrap();
            std::fs::write(backup.join("user.reg"), b"x").unwrap();
            history.fixes.push(FixRecord {
                id: fix_id,
                crash_id: "c".into(),
                recipe_id: "corrupt_prefix".into(),
                applied_at: index as i64 + 1,
                undone_at: None,
                outcome: FixOutcome::Pending,
                action: FixAction::RepairPrefix,
                undo: UndoAction::RestoreRegistry {
                    prefix: "/tmp/pfx".into(),
                    backup_dir: backup.display().to_string(),
                },
            });
        }
        save_history_in(&store, &game.id, &history).unwrap();
        let log_path = config::session_log(&game.id);
        std::fs::create_dir_all(log_path.parent().unwrap()).unwrap();
        std::fs::write(
            &log_path,
            "err:module:import_dll Library d3dx9_42.dll not found\n",
        )
        .unwrap();
        // Écriture impossible : l'historique enregistré et toutes les
        // sauvegardes restent intacts.
        FAIL_HISTORY_SAVE.with(|flag| flag.set(true));
        assert!(analyze_last_log_in(&store, &game, &settings(), 10).is_err());
        FAIL_HISTORY_SAVE.with(|flag| flag.set(false));
        let kept = load_history_in(&store, &game.id);
        assert_eq!(kept.fixes.len(), seeded);
        assert!(kept.fixes.iter().any(|fix| fix.id == "fix-000"));
        for index in 0..seeded {
            let backup = store
                .backup_root
                .join(format!("{}-fix-{index:03}", safe_file_stem(&game.id)));
            assert!(backup.is_dir(), "sauvegarde perdue : {}", backup.display());
        }
        // Écriture réussie : la troncature est enregistrée puis les
        // sauvegardes des anciens correctifs sont supprimées.
        analyze_last_log_in(&store, &game, &settings(), 11).unwrap();
        let saved = load_history_in(&store, &game.id);
        assert_eq!(saved.fixes.len(), MAX_FIXES);
        assert!(!saved.fixes.iter().any(|fix| fix.id == "fix-000"));
        assert!(!saved.fixes.iter().any(|fix| fix.id == "fix-001"));
        for index in 0..2 {
            assert!(
                !store
                    .backup_root
                    .join(format!("{}-fix-{index:03}", safe_file_stem(&game.id)))
                    .exists()
            );
        }
        assert!(
            store
                .backup_root
                .join(format!("{}-fix-002", safe_file_stem(&game.id)))
                .is_dir()
        );
        let _ = std::fs::remove_file(&log_path);
        let _ = std::fs::remove_dir_all(config::log_dir(&game.id));
        let _ = std::fs::remove_dir_all(&store_root);
    }

    #[test]
    fn un_echec_de_winetricks_garde_l_entree_et_la_sauvegarde_annulable() {
        let root =
            std::env::temp_dir().join(format!("quark-crash-wt-partial-{}", config::new_id()));
        let prefix = root.join("prefix");
        let game = fake_game(&root.join("game"), &prefix);
        let wine = prefix.join("pfx");
        std::fs::create_dir_all(wine.join("drive_c")).unwrap();
        std::fs::write(wine.join("user.reg"), b"AVANT").unwrap();
        let mut library = Library::default();
        library.games.push(game.clone());
        let (store, store_root) = temp_store("wt-partial");
        let proposal = FixProposal {
            id: "wt".into(),
            action: FixAction::Winetricks {
                verbs: vec!["vcrun2022".into()],
            },
            destructive: false,
        };
        let error = apply_fix_in(&store, &mut library, &game.id, "c", &proposal, 1).unwrap_err();
        assert!(error.contains("reste dans l'historique"), "{error}");
        let history = load_history_in(&store, &game.id);
        assert_eq!(history.fixes.len(), 1);
        assert_eq!(history.fixes[0].outcome, FixOutcome::NotHelped);
        let backup = store.backup_root.join(format!(
            "{}-{}",
            safe_file_stem(&game.id),
            history.fixes[0].id
        ));
        assert!(backup.join("user.reg").is_file(), "sauvegarde conservée");
        assert_eq!(std::fs::read(wine.join("user.reg")).unwrap(), b"AVANT");
        let fixed = history.fixes[0].clone();
        assert_eq!(
            undo_path(&fixed.undo),
            Some(wine.display().to_string().as_str())
        );
        undo_fix_in(&store, &mut library, &game.id, &fixed.id, 2).unwrap();
        assert_eq!(std::fs::read(wine.join("user.reg")).unwrap(), b"AVANT");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&store_root);
    }

    #[test]
    fn un_echec_partiel_de_recreation_garde_l_entree_et_la_sauvegarde() {
        let root =
            std::env::temp_dir().join(format!("quark-crash-recreate-partial-{}", config::new_id()));
        let prefix = root.join("prefix");
        let game = fake_game(&root.join("game"), &prefix);
        std::fs::create_dir_all(prefix.join("pfx").join("drive_c")).unwrap();
        std::fs::write(prefix.join("pfx").join("user.reg"), b"ANCIEN").unwrap();
        let mut library = Library::default();
        library.games.push(game.clone());
        let (store, store_root) = temp_store("recreate-partial");
        let recreate = FixProposal {
            id: "recreate".into(),
            action: FixAction::RecreatePrefix,
            destructive: true,
        };
        crate::disk::set_force_copy_move(true);
        crate::disk::set_remove_failure(true);
        let error = apply_fix_in(&store, &mut library, &game.id, "c", &recreate, 1).unwrap_err();
        crate::disk::set_force_copy_move(false);
        crate::disk::set_remove_failure(false);
        assert!(error.contains("reste dans l'historique"), "{error}");
        let history = load_history_in(&store, &game.id);
        assert_eq!(history.fixes.len(), 1);
        assert_eq!(history.fixes[0].outcome, FixOutcome::NotHelped);
        let backup = store.backup_root.join(format!(
            "{}-{}",
            safe_file_stem(&game.id),
            history.fixes[0].id
        ));
        assert!(backup.join("pfx").join("user.reg").is_file());
        assert!(prefix.is_dir(), "la source partielle reste en place");
        undo_fix_in(&store, &mut library, &game.id, &history.fixes[0].id, 2).unwrap();
        assert_eq!(
            std::fs::read(prefix.join("pfx").join("user.reg")).unwrap(),
            b"ANCIEN"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&store_root);
    }

    #[test]
    fn un_prefixe_partage_entre_jeux_est_refuse_avant_mutation() {
        let root = std::env::temp_dir().join(format!("quark-crash-shared-{}", config::new_id()));
        let prefix = root.join("prefix");
        let game = fake_game(&root.join("game"), &prefix);
        let wine = prefix.join("pfx");
        std::fs::create_dir_all(wine.join("drive_c")).unwrap();
        std::fs::write(wine.join("user.reg"), b"REGISTRE").unwrap();
        let mut other = fake_game(&root.join("autre"), &prefix);
        other.id = "jeu-partage".into();
        other.name = "Jeu partagé".into();
        let mut library = Library::default();
        library.games.push(game.clone());
        library.games.push(other);
        let (store, store_root) = temp_store("shared");
        let actions = [
            FixProposal {
                id: "repair".into(),
                action: FixAction::RepairPrefix,
                destructive: false,
            },
            FixProposal {
                id: "recreate".into(),
                action: FixAction::RecreatePrefix,
                destructive: true,
            },
            FixProposal {
                id: "wt".into(),
                action: FixAction::Winetricks {
                    verbs: vec!["vcrun2022".into()],
                },
                destructive: false,
            },
        ];
        for proposal in &actions {
            let error = apply_fix_in(&store, &mut library, &game.id, "c", proposal, 1).unwrap_err();
            assert!(
                error.contains("partagé") && error.contains("Jeu partagé"),
                "{error}"
            );
            assert_eq!(std::fs::read(wine.join("user.reg")).unwrap(), b"REGISTRE");
            assert!(wine.join("drive_c").is_dir());
        }
        assert!(load_history_in(&store, &game.id).fixes.is_empty());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&store_root);
    }

    #[test]
    fn des_liens_dans_drive_c_ou_les_registres_sont_refuses() {
        let root = std::env::temp_dir().join(format!("quark-crash-link-{}", config::new_id()));
        let prefix = root.join("prefix");
        let game = fake_game(&root.join("game"), &prefix);
        let mut library = Library::default();
        library.games.push(game.clone());
        let (store, store_root) = temp_store("link");
        let outside = root.join("ailleurs");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::create_dir_all(prefix.join("pfx")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, prefix.join("pfx").join("drive_c")).unwrap();
        let recreate = FixProposal {
            id: "recreate".into(),
            action: FixAction::RecreatePrefix,
            destructive: true,
        };
        let error = apply_fix_in(&store, &mut library, &game.id, "c", &recreate, 1).unwrap_err();
        assert!(error.contains("Lien symbolique"), "{error}");
        let wt = FixProposal {
            id: "wt".into(),
            action: FixAction::Winetricks {
                verbs: vec!["vcrun2022".into()],
            },
            destructive: false,
        };
        let error = apply_fix_in(&store, &mut library, &game.id, "c", &wt, 2).unwrap_err();
        assert!(error.contains("Lien symbolique"), "{error}");
        assert!(prefix.exists(), "le préfixe n'est pas déplacé");
        assert!(outside.is_dir());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&store_root);
    }

    #[test]
    fn l_annulation_refuse_un_lien_et_nettoie_le_prefixe_remplace() {
        let root = std::env::temp_dir().join(format!("quark-crash-undo-link-{}", config::new_id()));
        let prefix = root.join("prefix");
        let game = fake_game(&root.join("game"), &prefix);
        let wine = prefix.join("pfx");
        std::fs::create_dir_all(wine.join("drive_c")).unwrap();
        std::fs::write(wine.join("user.reg"), b"ANCIEN").unwrap();
        let mut library = Library::default();
        library.games.push(game.clone());
        let (store, store_root) = temp_store("undo-link");
        let recreate = FixProposal {
            id: "recreate".into(),
            action: FixAction::RecreatePrefix,
            destructive: true,
        };
        let fixed = apply_fix_in(&store, &mut library, &game.id, "c", &recreate, 1).unwrap();
        // Un lien symbolique occupe la place du préfixe : annulation refusée.
        let elsewhere = root.join("ailleurs");
        std::fs::create_dir_all(elsewhere.join("pfx").join("drive_c")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&elsewhere, &prefix).unwrap();
        let error = undo_fix_in(&store, &mut library, &game.id, &fixed.id, 2).unwrap_err();
        assert!(error.contains("Lien symbolique"), "{error}");
        assert!(elsewhere.join("pfx").join("drive_c").is_dir());
        // Nouveau préfixe ordinaire : l'ancien est restauré et le remplacement
        // est nettoyé après l'enregistrement de l'annulation.
        std::fs::remove_file(&prefix).unwrap();
        std::fs::create_dir_all(prefix.join("pfx").join("drive_c")).unwrap();
        std::fs::write(prefix.join("pfx").join("user.reg"), b"NOUVEAU").unwrap();
        undo_fix_in(&store, &mut library, &game.id, &fixed.id, 3).unwrap();
        assert_eq!(std::fs::read(wine.join("user.reg")).unwrap(), b"ANCIEN");
        let remplace = store.backup_root.join(format!("remplace-{}", fixed.id));
        assert!(!remplace.exists(), "dossier remplacé nettoyé");
        assert_eq!(
            load_history_in(&store, &game.id).fixes[0].outcome,
            FixOutcome::Undone
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&store_root);
    }
}
