//! Which installer put this copy of Ella here, what kind of place it runs
//! from, and whether another copy sits elsewhere, for the launch's
//! `ella_launch` event.
//!
//! On 2026-10-13 one tester's laptop ran 0.1.16, 0.1.19 and 0.1.20 in a day,
//! and its 0.1.20 drove 0.1.16's llama-server. Windows has two installers:
//! the NSIS one installs for the user under `%LOCALAPPDATA%`, the MSI for the
//! machine under Program Files. Each updates only itself, and both read the
//! same app data, so a laptop that has run both keeps two copies whose
//! telemetry lands in one file and cannot be told apart. This tells them
//! apart. Paths themselves are never written down: they hold the user's name.
//! Only the kind of place is.
//!
//! The Microsoft Store build is a third kind ([`STORE_BUILD`]): `msix`, in
//! the Store's own folder (`store`), and updated by the Store, never by Ella.

use std::path::PathBuf;

use serde::Serialize;

/// Whether this is the Microsoft Store build (the `store` feature): the
/// Store installs and updates it, so it has no self-update of its own.
pub const STORE_BUILD: bool = cfg!(feature = "store");

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Install {
    /// The installer that made this copy, as the bundler stamped it into the
    /// executable: `nsis`, `msi`, or `app` on macOS; `msix` for the Store
    /// build ([`STORE_BUILD`]). None for a build run straight from the source
    /// tree on Windows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundle: Option<&'static str>,
    /// `per_user` (the NSIS install), `per_machine` (the MSI), `store` (the
    /// Microsoft Store's own folder), `applications`
    /// or `user_applications` on macOS, `disk_image` for a copy run from its
    /// mounted .dmg (which can never update itself), `source` for a build in
    /// a checkout, or `other`.
    pub place: &'static str,
    /// The kinds of place that hold another copy of Ella.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also_at: Vec<&'static str>,
}

/// This launch's install.
pub fn describe() -> Install {
    let windows = cfg!(target_os = "windows");
    let places = known_places();
    let exe = std::env::current_exe().ok();
    let exe_text = exe
        .as_deref()
        .map(|exe| normalized(&exe.to_string_lossy(), windows));
    let place = exe_text
        .as_deref()
        .map_or("other", |exe| place_of(exe, &places, windows));
    let also_at = places
        .iter()
        .flat_map(|place| place.copies.iter().map(move |copy| (place.kind, copy)))
        .filter(|(_, copy)| copy.exists())
        .filter(|(_, copy)| {
            let copy = normalized(&copy.to_string_lossy(), windows);
            !exe_text
                .as_deref()
                .is_some_and(|exe| within(exe, &copy, windows))
        })
        .map(|(kind, _)| kind)
        .fold(Vec::new(), |mut kinds, kind| {
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
            kinds
        });
    Install {
        bundle: bundle(),
        place,
        also_at,
    }
}

/// Whether this is the Store build with the GitHub copy installed beside it
/// (NSIS per user, or the MSI per machine). The two share one lock and one
/// data folder, and the GitHub uninstaller's "Delete the application data" removes the
/// learners they share, so the Store build says so on Home.
pub fn store_beside_github() -> bool {
    STORE_BUILD && beside_github(&describe().also_at)
}

/// Whether another copy in `also_at` is one the GitHub installers put there.
fn beside_github(also_at: &[&str]) -> bool {
    also_at.iter().any(|kind| matches!(*kind, "per_user" | "per_machine"))
}

fn bundle() -> Option<&'static str> {
    use tauri::utils::config::BundleType;
    // Packed by makeappx, not the bundler, so nothing is stamped in it.
    if STORE_BUILD {
        return Some("msix");
    }
    Some(match tauri::utils::platform::bundle_type()? {
        BundleType::Nsis => "nsis",
        BundleType::Msi => "msi",
        BundleType::App | BundleType::Dmg => "app",
        BundleType::Deb => "deb",
        BundleType::Rpm => "rpm",
        BundleType::AppImage => "appimage",
        BundleType::Pacman => "pacman",
    })
}

/// A kind of place Ella is installed in: where it starts, and where a copy
/// installed there would be.
struct Place {
    kind: &'static str,
    root: PathBuf,
    copies: Vec<PathBuf>,
}

/// The names a GitHub installer gives Ella's executable: the crate's own,
/// as the bundler keeps it with no `mainBinaryName` set (the 0.1.31 NSIS
/// install is `%LOCALAPPDATA%\Ella\ella-tauri.exe`), and the product's.
#[cfg(target_os = "windows")]
const EXE_NAMES: [&str; 2] = ["ella-tauri.exe", "Ella.exe"];

/// Where a copy installed in each of `folders` would be, under either name.
#[cfg(target_os = "windows")]
fn copies_in(folders: &[PathBuf]) -> Vec<PathBuf> {
    folders
        .iter()
        .flat_map(|folder| EXE_NAMES.iter().map(move |name| folder.join(name)))
        .collect()
}

#[cfg(target_os = "windows")]
fn known_places() -> Vec<Place> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let mut places = Vec::new();
    if let Some(local) = var("LOCALAPPDATA") {
        places.push(Place {
            kind: "per_user",
            copies: copies_in(&[local.join("Ella"), local.join("Programs").join("Ella")]),
            root: local,
        });
    }
    // The Store installs into its own folder under Program Files, which is
    // looked at first: a copy there is the Store's, not the MSI's.
    if let Some(program_files) = var("ProgramFiles") {
        places.push(Place {
            kind: "store",
            root: program_files.join("WindowsApps"),
            copies: Vec::new(),
        });
    }
    for program_files in [var("ProgramFiles"), var("ProgramFiles(x86)")]
        .into_iter()
        .flatten()
    {
        places.push(Place {
            kind: "per_machine",
            copies: copies_in(&[program_files.join("Ella")]),
            root: program_files,
        });
    }
    places
}

#[cfg(not(target_os = "windows"))]
fn known_places() -> Vec<Place> {
    let mut places = vec![
        Place {
            kind: "applications",
            root: PathBuf::from("/Applications"),
            copies: vec![PathBuf::from("/Applications/Ella.app")],
        },
        Place {
            kind: "disk_image",
            root: PathBuf::from("/Volumes"),
            copies: Vec::new(),
        },
    ];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let applications = home.join("Applications");
        places.push(Place {
            kind: "user_applications",
            copies: vec![applications.join("Ella.app")],
            root: applications,
        });
    }
    places
}

/// What kind of place `exe` (normalized) runs from.
fn place_of(exe: &str, places: &[Place], windows: bool) -> &'static str {
    let sep = if windows { '\\' } else { '/' };
    let built = ["debug", "release"]
        .iter()
        .any(|profile| exe.contains(&format!("{sep}target{sep}{profile}{sep}")));
    if built {
        return "source";
    }
    places
        .iter()
        .find(|place| {
            within(
                exe,
                &normalized(&place.root.to_string_lossy(), windows),
                windows,
            )
        })
        .map_or("other", |place| place.kind)
}

/// A path written the one way two spellings of it can be compared: Windows
/// paths are case-blind, may come with `/` for `\`, and from `current_exe`
/// may carry the `\\?\` prefix.
fn normalized(path: &str, windows: bool) -> String {
    if !windows {
        return path.to_owned();
    }
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    path.replace('/', "\\").to_lowercase()
}

/// Whether `path` is `root` or inside it.
fn within(path: &str, root: &str, windows: bool) -> bool {
    let sep = if windows { '\\' } else { '/' };
    let root = root.trim_end_matches(sep);
    !root.is_empty() && (path == root || path.starts_with(&format!("{root}{sep}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows_places() -> Vec<Place> {
        vec![
            Place {
                kind: "per_user",
                root: PathBuf::from(r"C:\Users\Asha\AppData\Local"),
                copies: Vec::new(),
            },
            Place {
                kind: "store",
                root: PathBuf::from(r"C:\Program Files\WindowsApps"),
                copies: Vec::new(),
            },
            Place {
                kind: "per_machine",
                root: PathBuf::from(r"C:\Program Files"),
                copies: Vec::new(),
            },
        ]
    }

    #[test]
    fn a_windows_copy_is_placed_whatever_the_spelling_of_its_path() {
        let places = windows_places();
        let at = |exe: &str| place_of(&normalized(exe, true), &places, true);
        assert_eq!(
            at(r"\\?\C:\Users\Asha\AppData\Local\Ella\Ella.exe"),
            "per_user"
        );
        assert_eq!(at(r"c:/users/asha/appdata/local/Ella/Ella.exe"), "per_user");
        assert_eq!(at(r"C:\Program Files\Ella\Ella.exe"), "per_machine");
        assert_eq!(
            at(r"C:\Program Files\WindowsApps\NavGurukul.Ella_0.1.32.0_x64__8wekyb3d8bbwe\Ella\Ella.exe"),
            "store",
            "the Store's copy, not the MSI's"
        );
        assert_eq!(
            at(r"C:\Program Files (x86)\Ella\Ella.exe"),
            "other",
            "not inside Program Files"
        );
        assert_eq!(
            at(r"C:\Users\Asha\Desktop\ella_tauri\src-tauri\target\release\Ella.exe"),
            "source"
        );
        assert_eq!(at(r"D:\Ella\Ella.exe"), "other");
    }

    #[test]
    fn a_mac_copy_is_placed_and_a_dmg_is_told_apart() {
        let places = vec![
            Place {
                kind: "applications",
                root: PathBuf::from("/Applications"),
                copies: Vec::new(),
            },
            Place {
                kind: "disk_image",
                root: PathBuf::from("/Volumes"),
                copies: Vec::new(),
            },
        ];
        let at = |exe: &str| place_of(exe, &places, false);
        assert_eq!(
            at("/Applications/Ella.app/Contents/MacOS/ella-tauri"),
            "applications"
        );
        assert_eq!(
            at("/Volumes/Ella/Ella.app/Contents/MacOS/ella-tauri"),
            "disk_image"
        );
        assert_eq!(
            at("/Applicationsfoo/Ella.app/Contents/MacOS/ella-tauri"),
            "other"
        );
        assert_eq!(
            at("/Users/asha/ella_tauri/src-tauri/target/debug/ella-tauri"),
            "source"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn the_stores_folder_is_looked_at_before_program_files() {
        let places = known_places();
        let program_files = std::env::var("ProgramFiles").unwrap();
        let at = |exe: String| place_of(&normalized(&exe, true), &places, true);
        assert_eq!(at(format!(r"{program_files}\WindowsApps\NavGurukul.Ella_0.1.32.0_x64__ab12\Ella.exe")), "store");
        assert_eq!(at(format!(r"{program_files}\Ella\Ella.exe")), "per_machine");
    }

    /// The GitHub installers name the executable after the crate: the NSIS
    /// install of 0.1.31 is `%LOCALAPPDATA%\Ella\ella-tauri.exe`, which a
    /// look for `Ella.exe` alone never found (#130 review).
    #[cfg(target_os = "windows")]
    #[test]
    fn a_github_copy_is_known_by_the_name_its_installer_gives_it() {
        let local = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap());
        let program_files = PathBuf::from(std::env::var("ProgramFiles").unwrap());
        let places = known_places();
        let copies = |kind: &str| -> Vec<PathBuf> {
            places.iter().filter(|place| place.kind == kind).flat_map(|place| place.copies.clone()).collect()
        };
        assert!(copies("per_user").contains(&local.join("Ella").join("ella-tauri.exe")));
        assert!(copies("per_user").contains(&local.join("Ella").join("Ella.exe")));
        assert!(copies("per_user").contains(&local.join("Programs").join("Ella").join("ella-tauri.exe")));
        assert!(copies("per_machine").contains(&program_files.join("Ella").join("ella-tauri.exe")));
    }

    #[test]
    fn a_build_says_whether_it_is_the_stores() {
        assert_eq!(STORE_BUILD, cfg!(feature = "store"));
        // Run from target/ in tests, so only the Store build names a bundle.
        assert_eq!(describe().bundle == Some("msix"), STORE_BUILD);
    }

    #[test]
    fn the_launch_says_where_it_runs_and_never_the_path() {
        let install = describe();
        let json = serde_json::to_string(&install).unwrap();
        assert!(
            !json.contains('/') && !json.contains('\\'),
            "no path in {json}"
        );
        // `cargo test` runs from target/debug/deps.
        assert_eq!(install.place, "source");
    }

    #[test]
    fn the_store_build_knows_the_github_copy_beside_it() {
        // The NSIS install (per user) or the MSI (per machine) shares the
        // Store build's learners; a copy in a checkout or elsewhere does not
        // come from GitHub's installers.
        assert!(beside_github(&["per_user"]));
        assert!(beside_github(&["source", "per_machine"]));
        assert!(!beside_github(&[]));
        assert!(!beside_github(&["store", "other"]));
        // Only the Store build ever says so.
        if !STORE_BUILD {
            assert!(!store_beside_github());
        }
    }
}
