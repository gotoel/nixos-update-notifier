//! Configuration: TOML file, loaded from `$XDG_CONFIG_HOME/nixos-update-notifier/config.toml`
//! by default (overridable with `--config`).
//!
//! Everything the tool does is driven from here — nothing is hardcoded to a particular
//! machine. See `config.example.toml` in the repo for a documented template.

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Default check cadence if the user does not set one.
const DEFAULT_INTERVAL_SECS: u64 = 6 * 60 * 60; // 6 hours

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Absolute path to the flake repository (the directory containing `flake.nix`).
    pub flake_path: PathBuf,

    /// The `nixosConfigurations.<name>` attribute to evaluate/rebuild, e.g. `nixos-x1`.
    pub host_attr: String,

    /// Inputs to advance during a check/apply. If empty, *all* inputs are candidates
    /// EXCEPT those in `exclude_inputs`. If non-empty, ONLY these inputs are advanced
    /// (still minus anything also present in `exclude_inputs`).
    #[serde(default)]
    pub update_inputs: Vec<String>,

    /// Inputs that must NEVER be advanced (e.g. a rev-pinned `nixpkgs-kernel` that
    /// provides the kernel + ZFS). Always skipped, even if listed in `update_inputs`.
    #[serde(default)]
    pub exclude_inputs: Vec<String>,

    /// Background check cadence, in seconds.
    #[serde(default = "default_interval_secs", rename = "interval")]
    pub interval_secs: u64,

    /// Whether to fire desktop notifications when updates appear.
    #[serde(default = "default_true")]
    pub notify: bool,

    /// Which nixpkgs to resolve `meta.changelog` attributes against when rendering the
    /// update list. If unset, the `nixpkgs` from the candidate lock is used — the revision
    /// the pending update would install, already fetched, so nothing is downloaded to read
    /// it. Set this only if the flake names its nixpkgs something other than `nixpkgs`.
    ///
    /// Pin it to a revision: an unpinned ref (the registry alias `nixpkgs`, or a branch)
    /// downloads on every check and reports whatever it points at today rather than the
    /// version being offered. It must also be nixpkgs-shaped — attributes are read from
    /// `legacyPackages.<system>`, for the system this machine evaluates as, which is not
    /// necessarily the system a cross-built or remote host attribute targets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nixpkgs_ref_for_changelogs: Option<String>,

    /// Look for new NixOS stable releases and offer an upgrade. Only ever notifies; the
    /// upgrade itself is a separate, explicit action.
    #[serde(default = "default_true")]
    pub check_releases: bool,

    /// Inputs a release upgrade moves to the new release branch. The first of these the
    /// flake has decides which release the system is on; if it is not on a `nixos-YY.MM`
    /// branch, or is excluded, no upgrade is offered. `exclude_inputs` still wins.
    #[serde(default = "default_release_inputs")]
    pub release_inputs: Vec<String>,

    /// Pulse the tray icon while package updates are waiting. This sets the tray item's
    /// `NeedsAttention` status, which Plasma shows as a pulsing icon. Off, the icon still
    /// changes to `icons.updates_available` but stays still.
    #[serde(default = "default_true")]
    pub pulse_tray_icon: bool,

    // NOTE: there is deliberately no `rebuild_extra_args` option. Arbitrary arguments
    // forwarded into root's `nixos-rebuild` (`--override-input`, `-I`, `--substituters`, …)
    // would let anything that can write this file change what root evaluates and builds —
    // materially more than "rebuild my machine", and invisible on the polkit prompt. If a
    // specific option is ever needed, add it as a typed, vetted field rather than a
    // free-form pass-through. `deny_unknown_fields` means an old config carrying the key
    // fails loudly instead of silently ignoring it.
    /// Icon theme names for each tray state. Freedesktop icon names are resolved by the
    /// active KDE/Plasma icon theme; override here if your theme lacks them.
    /// Not written when it is the default, so a file saved by the Settings window keeps
    /// following the defaults when they change.
    #[serde(default, skip_serializing_if = "Icons::is_default")]
    pub icons: Icons,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Icons {
    pub idle: String,
    pub checking: String,
    /// A privileged rebuild is running — distinct from `checking`, which is the
    /// read-only look for updates.
    pub applying: String,
    /// System derivation changed but no package versions did — a deliberately low-key
    /// state, so it uses a quieter icon than `updates_available`.
    pub system_changes: String,
    pub updates_available: String,
    pub error: String,
}

impl Default for Icons {
    fn default() -> Self {
        // Names verified to exist in Breeze (KDE's default theme) — this is the
        // `update-*` status family KDE's own updater uses, plus `view-refresh` and
        // `dialog-error` from the standard action/status sets.
        //
        // Do not be tempted by plausible-sounding freedesktop names: `nix-snowflake`
        // (needs the nixos-icons package), `emblem-synchronizing` and
        // `software-update-available` are NOT in Breeze, and an unresolvable name makes
        // the tray item render as a blank gap with no error anywhere.
        //
        // On a non-KDE desktop these may not resolve either; override them in `[icons]`.
        Self {
            idle: "update-none".into(),
            checking: "view-refresh".into(),
            applying: "system-software-update".into(),
            // This fork's own icons (share/icons/hicolor, installed with the package): an
            // orange dot for waiting updates and a red one for a failure, whatever the icon
            // theme does with its `update-*` icons (Win11 themes draw a blue dot).
            system_changes: "nixos-update-notifier-updates".into(),
            updates_available: "nixos-update-notifier-updates".into(),
            error: "nixos-update-notifier-error".into(),
        }
    }
}

impl Icons {
    pub fn is_default(&self) -> bool {
        *self == Icons::default()
    }

    /// The defaults before this fork had its own tray icons. The Settings window used to
    /// write every icon into the file, so a saved file holds exactly this set; it is read
    /// as "the defaults", not as a choice.
    fn old_defaults() -> Self {
        Self {
            idle: "update-none".into(),
            checking: "view-refresh".into(),
            applying: "system-software-update".into(),
            system_changes: "update-low".into(),
            updates_available: "update-medium".into(),
            error: "dialog-error".into(),
        }
    }
}

fn default_interval_secs() -> u64 {
    DEFAULT_INTERVAL_SECS
}
fn default_true() -> bool {
    true
}
pub fn default_release_inputs() -> Vec<String> {
    vec!["nixpkgs".into(), "home-manager".into()]
}

impl Config {
    /// Resolve the config path: explicit `--config`, else the XDG default.
    pub fn resolve_path(explicit: Option<PathBuf>) -> Result<PathBuf> {
        if let Some(p) = explicit {
            return Ok(p);
        }
        let dirs = ProjectDirs::from("org", "nixos", "nixos-update-notifier")
            .context("could not determine XDG config directory")?;
        Ok(dirs.config_dir().join("config.toml"))
    }

    /// Load and validate a config from a TOML file.
    pub fn load(path: &Path) -> Result<Config> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading config file {}", path.display()))?;
        let mut cfg: Config = toml::from_str(&text)
            .with_context(|| format!("parsing config file {}", path.display()))?;
        if cfg.icons == Icons::old_defaults() {
            cfg.icons = Icons::default();
        }
        cfg.validate()?;
        Ok(cfg)
    }

    fn validate(&self) -> Result<()> {
        anyhow::ensure!(
            self.flake_path.is_absolute(),
            "flake_path must be an absolute path (got {})",
            self.flake_path.display()
        );
        anyhow::ensure!(!self.host_attr.is_empty(), "host_attr must not be empty");
        anyhow::ensure!(
            self.interval_secs >= 60,
            "interval must be at least 60 seconds"
        );
        Ok(())
    }

    pub fn interval(&self) -> Duration {
        Duration::from_secs(self.interval_secs)
    }

    /// Compute the effective set of input names to advance, given the inputs that
    /// actually exist in the flake (`available`). Honors `update_inputs` (allow-list)
    /// and always subtracts `exclude_inputs`.
    pub fn effective_update_inputs(&self, available: &[String]) -> Vec<String> {
        let excluded: std::collections::HashSet<&str> =
            self.exclude_inputs.iter().map(String::as_str).collect();

        let candidates: Vec<&str> = if self.update_inputs.is_empty() {
            available.iter().map(String::as_str).collect()
        } else {
            self.update_inputs.iter().map(String::as_str).collect()
        };

        candidates
            .into_iter()
            .filter(|name| !excluded.contains(name))
            // Only keep names that really exist in the flake, so a typo can't silently
            // become a no-op that looks like "no updates".
            .filter(|name| available.iter().any(|a| a == name))
            .map(String::from)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Config {
        Config {
            flake_path: PathBuf::from("/home/u/cfg"),
            host_attr: "nixos-x1".into(),
            update_inputs: vec![],
            exclude_inputs: vec![],
            interval_secs: DEFAULT_INTERVAL_SECS,
            notify: true,
            nixpkgs_ref_for_changelogs: None,
            check_releases: true,
            release_inputs: default_release_inputs(),
            pulse_tray_icon: true,
            icons: Icons::default(),
        }
    }

    #[test]
    fn exclude_wins_over_allow_list() {
        let mut c = base();
        c.update_inputs = vec!["nixpkgs".into(), "nixpkgs-kernel".into()];
        c.exclude_inputs = vec!["nixpkgs-kernel".into()];
        let avail = vec![
            "nixpkgs".to_string(),
            "nixpkgs-kernel".to_string(),
            "home-manager".to_string(),
        ];
        assert_eq!(c.effective_update_inputs(&avail), vec!["nixpkgs"]);
    }

    #[test]
    fn empty_allow_list_means_all_minus_excluded() {
        let mut c = base();
        c.exclude_inputs = vec!["nixpkgs-kernel".into()];
        let avail = vec![
            "nixpkgs".to_string(),
            "nixpkgs-kernel".to_string(),
            "home-manager".to_string(),
        ];
        assert_eq!(
            c.effective_update_inputs(&avail),
            vec!["nixpkgs", "home-manager"]
        );
    }

    #[test]
    fn nonexistent_input_is_dropped() {
        let mut c = base();
        c.update_inputs = vec!["nixpkgs".into(), "typo-input".into()];
        let avail = vec!["nixpkgs".to_string()];
        assert_eq!(c.effective_update_inputs(&avail), vec!["nixpkgs"]);
    }

    #[test]
    fn parses_minimal_toml() {
        let toml = r#"
            flake_path = "/home/u/cfg"
            host_attr = "nixos-x1"
            exclude_inputs = ["nixpkgs-kernel"]
        "#;
        let c: Config = toml::from_str(toml).unwrap();
        c.validate().unwrap();
        assert_eq!(c.interval_secs, DEFAULT_INTERVAL_SECS);
        assert!(c.notify);
        assert_eq!(c.exclude_inputs, vec!["nixpkgs-kernel"]);
        assert!(c.check_releases);
        assert_eq!(c.release_inputs, vec!["nixpkgs", "home-manager"]);
        assert!(c.pulse_tray_icon, "an existing config keeps the pulsing tray icon");
    }

    #[test]
    fn the_pulsing_tray_icon_can_be_turned_off() {
        let toml = r#"
            flake_path = "/home/u/cfg"
            host_attr = "nixos-x1"
            pulse_tray_icon = false
        "#;
        let c: Config = toml::from_str(toml).unwrap();
        assert!(!c.pulse_tray_icon);
        // And it survives the Settings window's save.
        let saved = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&saved).unwrap();
        assert!(!back.pulse_tray_icon);
    }

    #[test]
    fn default_icons_are_not_saved_and_old_saved_defaults_follow_the_new_ones() {
        let c = base();
        let saved = toml::to_string_pretty(&c).unwrap();
        assert!(!saved.contains("[icons]"), "default icons are left out: {saved}");

        let dir = std::env::temp_dir().join(format!("nun-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let old = Config { icons: Icons::old_defaults(), ..base() };
        std::fs::write(&path, toml::to_string_pretty(&old).unwrap()).unwrap();
        assert_eq!(Config::load(&path).unwrap().icons, Icons::default());

        // A real choice is kept.
        let mut chosen = Icons::default();
        chosen.updates_available = "my-icon".into();
        let mine = Config { icons: chosen.clone(), ..base() };
        std::fs::write(&path, toml::to_string_pretty(&mine).unwrap()).unwrap();
        assert_eq!(Config::load(&path).unwrap().icons, chosen);
        std::fs::remove_dir_all(&dir).ok();
    }
}
