use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "platform", rename_all = "camelCase")]
pub enum Game {
    Steam {
        id: String,
        name: String,
        app_id: u32,
        install_path: String,
    },
    Epic {
        id: String,
        name: String,
        app_name: String,
        catalog_namespace: Option<String>,
        catalog_item_id: Option<String>,
        install_path: String,
        version: Option<String>,
    },
    Manual {
        id: String,
        name: String,
        executable_path: String,
    },
}
impl Game {
    pub fn platform(&self) -> &'static str {
        match self {
            Self::Steam { .. } => "steam",
            Self::Epic { .. } => "epic",
            Self::Manual { .. } => "manual",
        }
    }
    pub fn id(&self) -> &str {
        match self {
            Self::Steam { id, .. } | Self::Epic { id, .. } | Self::Manual { id, .. } => id,
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Self::Steam { name, .. } | Self::Epic { name, .. } | Self::Manual { name, .. } => name,
        }
    }
}
#[derive(Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub games: Vec<Game>,
    pub steam_found: bool,
    pub epic_found: bool,
    pub epic_manifest_path: Option<String>,
    pub library_paths: Vec<String>,
    pub warnings: Vec<String>,
    pub data_path: String,
    pub details: std::collections::BTreeMap<String, GameInfo>,
    pub scan_duration_ms: f64,
}
#[derive(Clone, Default, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    pub version: Option<String>,
    pub version_source: String,
    pub observed_at: Option<f64>,
    pub reported_bytes: Option<f64>,
    pub is_tool: bool,
}

#[derive(Clone, Default, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PlatformFilter {
    #[default]
    All,
    Steam,
    Epic,
    Manual,
}
#[derive(Clone, Default, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SortOrder {
    #[default]
    NameAsc,
    NameDesc,
    Platform,
    SizeDesc,
}
#[derive(Clone, Default, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum LaunchMode {
    #[default]
    KeepOpen,
    Strict,
    Tracking,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub favorites: Vec<String>,
    pub platform: PlatformFilter,
    pub sort: SortOrder,
    pub launch_mode: LaunchMode,
    pub telemetry_enabled: bool,
    #[serde(default = "default_interval")]
    pub sample_interval_secs: u32,
    pub controller_enabled: bool,
    pub show_tools: bool,
    pub process_matches: std::collections::BTreeMap<String, String>,
}
fn default_interval() -> u32 {
    2
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            favorites: Vec::new(),
            platform: PlatformFilter::All,
            sort: SortOrder::NameAsc,
            launch_mode: LaunchMode::KeepOpen,
            telemetry_enabled: false,
            sample_interval_secs: 2,
            controller_enabled: false,
            show_tools: false,
            process_matches: Default::default(),
        }
    }
}

#[cfg(test)]
mod bindings_tests {
    use super::*;
    use ts_rs::TS;
    fn typescript() -> String {
        let declarations = [
            Game::decl(),
            Library::decl(),
            PlatformFilter::decl(),
            SortOrder::decl(),
            Preferences::decl(),
            LaunchMode::decl(),
            crate::low_ram::LaunchOutcome::decl(),
            crate::low_ram::LaunchResponse::decl(),
            GameInfo::decl(),
            crate::storage::StorageMeasurement::decl(),
            crate::session::SessionRecord::decl(),
            crate::session::GameStats::decl(),
            crate::session::PeriodStats::decl(),
            crate::session::StatsReport::decl(),
            crate::session::TelemetrySample::decl(),
            crate::cloud::Reachability::decl(),
            crate::cloud::CloudStatus::decl(),
            crate::cloud::CloudPowerAction::decl(),
            crate::cloud::CloudPowerResult::decl(),
            crate::console::ConsoleState::decl(),
            crate::console::GameAction::decl(),
        ];
        format!(
            "// Generated from Rust models.rs. Run cargo test export_frontend_types -- --ignored.\n{}\n",
            declarations
                .iter()
                .map(|declaration| format!("export {declaration}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
    #[test]
    fn frontend_types_match_rust_contract() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/services/models.ts");
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            typescript(),
            "Regenerate frontend bindings after changing Rust DTOs"
        );
    }
    #[test]
    #[ignore = "Regenerates the checked-in TypeScript DTOs after an intentional Rust model change"]
    fn export_frontend_types() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/services/models.ts");
        std::fs::write(path, typescript()).unwrap();
    }
}
