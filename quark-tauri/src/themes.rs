//! Palettes reprises de `src/theme.rs` pour l'interface Tauri.
//! Chaque valeur est une couleur CSS `#RRGGBB`.

pub struct ThemeDef {
    pub id: &'static str,
    pub label: &'static str,
    pub bg: &'static str,
    pub panel: &'static str,
    pub surface: &'static str,
    pub surface_hover: &'static str,
    pub border: &'static str,
    pub row_selected: &'static str,
    pub text: &'static str,
    pub text_dim: &'static str,
    pub text_faint: &'static str,
    pub accent: &'static str,
    pub accent_hover: &'static str,
    pub accent_pressed: &'static str,
    pub danger: &'static str,
    pub header: &'static str,
}

pub const THEMES: &[ThemeDef] = &[
    ThemeDef {
        id: "amoled",
        label: "AMOLED",
        bg: "#000000",
        panel: "#050505",
        surface: "#0d0d0d",
        surface_hover: "#171717",
        border: "#262626",
        row_selected: "#161616",
        text: "#f5f5f5",
        text_dim: "#a8a8a8",
        text_faint: "#8a8a8a",
        accent: "#2e9bff",
        accent_hover: "#5cb4ff",
        accent_pressed: "#1b7fd8",
        danger: "#ff5c5c",
        header: "#000000",
    },
    ThemeDef {
        id: "graphite",
        label: "Graphite",
        bg: "#0b0e11",
        panel: "#12161b",
        surface: "#1a2027",
        surface_hover: "#232b34",
        border: "#2a323c",
        row_selected: "#1b2a38",
        text: "#e3e7eb",
        text_dim: "#98a2ac",
        text_faint: "#7e8994",
        accent: "#1a9fff",
        accent_hover: "#3fb0ff",
        accent_pressed: "#0f7fd0",
        danger: "#d94141",
        header: "#12161b",
    },
    ThemeDef {
        id: "catppuccin_mocha",
        label: "Catppuccin Mocha",
        bg: "#11111b",
        panel: "#181825",
        surface: "#313244",
        surface_hover: "#45475a",
        border: "#585b70",
        row_selected: "#303858",
        text: "#cdd6f4",
        text_dim: "#a6adc8",
        text_faint: "#969cb6",
        accent: "#89b4fa",
        accent_hover: "#b4befe",
        accent_pressed: "#7497d4",
        danger: "#f38ba8",
        header: "#1e1e2e",
    },
    ThemeDef {
        id: "catppuccin_macchiato",
        label: "Catppuccin Macchiato",
        bg: "#181926",
        panel: "#1e2030",
        surface: "#363a4f",
        surface_hover: "#494d64",
        border: "#5b6078",
        row_selected: "#354062",
        text: "#cad3f5",
        text_dim: "#afb7d6",
        text_faint: "#9ea6c3",
        accent: "#8aadf4",
        accent_hover: "#b7bdf8",
        accent_pressed: "#728ecc",
        danger: "#ed8796",
        header: "#24273a",
    },
    ThemeDef {
        id: "catppuccin_frappe",
        label: "Catppuccin Frappé",
        bg: "#232634",
        panel: "#292c3c",
        surface: "#414559",
        surface_hover: "#515670",
        border: "#626880",
        row_selected: "#3e4b6b",
        text: "#c6d0f5",
        text_dim: "#bdc7ea",
        text_faint: "#abb4d5",
        accent: "#8caaee",
        accent_hover: "#b5bff4",
        accent_pressed: "#738bc4",
        danger: "#e7828b",
        header: "#303446",
    },
    ThemeDef {
        id: "dracula",
        label: "Dracula",
        bg: "#1e1f29",
        panel: "#21222c",
        surface: "#343746",
        surface_hover: "#44475a",
        border: "#55586b",
        row_selected: "#383552",
        text: "#f8f8f2",
        text_dim: "#bfc7d5",
        text_faint: "#9ba2b4",
        accent: "#bd93f9",
        accent_hover: "#caa9fa",
        accent_pressed: "#9b76d0",
        danger: "#ff5555",
        header: "#282a36",
    },
    ThemeDef {
        id: "nord",
        label: "Nord",
        bg: "#242933",
        panel: "#2e3440",
        surface: "#3b4252",
        surface_hover: "#434c5e",
        border: "#4c566a",
        row_selected: "#3a4b5a",
        text: "#eceff4",
        text_dim: "#d8dee9",
        text_faint: "#a7b0c0",
        accent: "#88c0d0",
        accent_hover: "#8fbcbb",
        accent_pressed: "#5e8797",
        danger: "#bf616a",
        header: "#2e3440",
    },
    ThemeDef {
        id: "gruvbox_dark",
        label: "Gruvbox Dark",
        bg: "#1d2021",
        panel: "#282828",
        surface: "#32302f",
        surface_hover: "#3c3836",
        border: "#504945",
        row_selected: "#3d382a",
        text: "#ebdbb2",
        text_dim: "#bdae93",
        text_faint: "#a59882",
        accent: "#fabd2f",
        accent_hover: "#fbd24a",
        accent_pressed: "#d79921",
        danger: "#fb4934",
        header: "#282828",
    },
    ThemeDef {
        id: "tokyo_night",
        label: "Tokyo Night",
        bg: "#16161e",
        panel: "#1a1b26",
        surface: "#24283b",
        surface_hover: "#2f354f",
        border: "#414868",
        row_selected: "#283a5b",
        text: "#c0caf5",
        text_dim: "#a9b1d6",
        text_faint: "#888fb6",
        accent: "#7aa2f7",
        accent_hover: "#9ab8fa",
        accent_pressed: "#5e7fc9",
        danger: "#f7768e",
        header: "#1a1b26",
    },
    ThemeDef {
        id: "rose_pine",
        label: "Rosé Pine",
        bg: "#191724",
        panel: "#1f1d2e",
        surface: "#26233a",
        surface_hover: "#312d48",
        border: "#403d52",
        row_selected: "#362f50",
        text: "#e0def4",
        text_dim: "#9e9ab7",
        text_faint: "#8f8ba7",
        accent: "#c4a7e7",
        accent_hover: "#d5bef0",
        accent_pressed: "#a386c4",
        danger: "#eb6f92",
        header: "#1f1d2e",
    },
    ThemeDef {
        id: "everforest",
        label: "Everforest",
        bg: "#232a2e",
        panel: "#2b3339",
        surface: "#323c41",
        surface_hover: "#3d484d",
        border: "#475258",
        row_selected: "#3a4a40",
        text: "#d3c6aa",
        text_dim: "#b8b8a5",
        text_faint: "#a4a797",
        accent: "#a7c080",
        accent_hover: "#bad192",
        accent_pressed: "#869d62",
        danger: "#e67e80",
        header: "#2b3339",
    },
    ThemeDef {
        id: "one_dark",
        label: "One Dark",
        bg: "#21252b",
        panel: "#282c34",
        surface: "#2c313a",
        surface_hover: "#353b45",
        border: "#3e4451",
        row_selected: "#2f3e52",
        text: "#abb2bf",
        text_dim: "#a4abb8",
        text_faint: "#939aa7",
        accent: "#61afef",
        accent_hover: "#8ac7f5",
        accent_pressed: "#4a8cc4",
        danger: "#e06c75",
        header: "#282c34",
    },
    ThemeDef {
        id: "kanagawa",
        label: "Kanagawa",
        bg: "#16161d",
        panel: "#1f1f28",
        surface: "#2a2a37",
        surface_hover: "#363646",
        border: "#444455",
        row_selected: "#2d3552",
        text: "#dcd7ba",
        text_dim: "#c8c093",
        text_faint: "#969484",
        accent: "#7e9cd8",
        accent_hover: "#9bb4e8",
        accent_pressed: "#5f79ae",
        danger: "#e46876",
        header: "#1f1f28",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(hex: &str) -> f64 {
        let value = hex.trim_start_matches('#');
        let channel = |start: usize| {
            let raw = u8::from_str_radix(&value[start..start + 2], 16).unwrap_or(0) as f64 / 255.0;
            if raw <= 0.03928 {
                raw / 12.92
            } else {
                ((raw + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4)
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let (light, dark) = {
            let left = relative_luminance(a);
            let right = relative_luminance(b);
            if left >= right {
                (left, right)
            } else {
                (right, left)
            }
        };
        (light + 0.05) / (dark + 0.05)
    }

    #[test]
    fn les_themes_integres_ont_un_contraste_lisible() {
        for theme in THEMES {
            assert!(
                contrast(theme.text, theme.bg) >= 4.5,
                "{} texte/fond",
                theme.id
            );
            assert!(
                contrast(theme.text_dim, theme.bg) >= 4.5,
                "{} texte discret/fond",
                theme.id
            );
        }
    }
}
