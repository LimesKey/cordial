//! One line at the first frame on what else is in the process: overlays and layers
//! known by name, and how many other libraries are not the system's. No paths, as
//! they can hold a user's name, and log reports send this line (ADR-101).

use std::collections::BTreeSet;

/// Lower-case parts of a library's file name, and what it is called here.
const KNOWN: &[(&str, &str)] = &[
    ("mangohud", "MangoHud"),
    ("vkbasalt", "vkBasalt"),
    ("obs_vkcapture", "OBS"),
    ("obs_glcapture", "OBS"),
    ("vklayer_obs", "OBS"),
    ("frameflux", "frameflux"),
    ("gameoverlayrenderer", "Steam overlay"),
    ("steamoverlayvulkanlayer", "Steam overlay"),
];

/// Where a distribution, Flatpak or Nix puts libraries.
const SYSTEM: &[&str] =
    &["/usr/", "/lib/", "/lib64/", "/app/", "/nix/store/", "/gnu/store/", "/run/host/", "/run/opengl-driver"];

/// Say it, on a thread of its own: the caller is presenting the first frame.
pub(super) fn report() {
    let scan = || {
        let Ok(maps) = std::fs::read_to_string("/proc/self/maps") else { return };
        // Cordial's own: beside its program, or in its AppImage.
        let own = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_str()?.to_owned() + "/"));
        let appdir = std::env::var("APPDIR").ok().map(|dir| dir + "/");
        let own: Vec<String> = [own, appdir].into_iter().flatten().collect();
        tracing::info!(target: "graphics", "{}", line(&maps, &own));
    };
    if let Err(why) = std::thread::Builder::new().name("overlay-scan".into()).spawn(scan) {
        tracing::debug!(target: "graphics", "overlays not looked for: {why}");
    }
}

fn line(maps: &str, own: &[String]) -> String {
    let libraries: BTreeSet<&str> = maps
        .lines()
        .filter_map(|line| Some(&line[line.find('/')?..]))
        .map(|path| path.strip_suffix(" (deleted)").unwrap_or(path))
        .filter(|path| !path.starts_with("/memfd:") && name(path).contains(".so"))
        .collect();
    // Roblox's own are beside its library.
    let roblox = libraries.iter().find_map(|path| path.strip_suffix("libroblox.so"));
    let (mut known, mut other) = (BTreeSet::new(), 0);
    for path in &libraries {
        let file = name(path).to_ascii_lowercase();
        if let Some((_, called)) = KNOWN.iter().find(|(part, _)| file.contains(part)) {
            known.insert(*called);
        } else if !SYSTEM.iter().any(|dir| path.starts_with(dir))
            && !own.iter().any(|dir| path.starts_with(dir.as_str()))
            && !roblox.is_some_and(|dir| path.starts_with(dir))
        {
            other += 1;
        }
    }
    let known = if known.is_empty() { "none".to_owned() } else { known.into_iter().collect::<Vec<_>>().join(", ") };
    format!("overlays loaded: {known}; other non-system libraries: {other}")
}

fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlays_are_named_and_the_rest_only_counted() {
        let map = |path: &str| format!("7f00-7f01 r-xp 00000000 103:02 12 {path}\n");
        let maps: String = [
            "/usr/lib/mangohud/libMangoHud.so",
            "/usr/lib/libc.so.6",
            "/home/sam/.local/share/Steam/ubuntu12_64/gameoverlayrenderer.so",
            "/home/sam/Secret Things/libsecret.so.1",
            "/home/sam/Secret Things/libsecret.so.1",
            "/home/sam/builds/1/libroblox.so",
            "/home/sam/builds/1/libfmod.so",
            "/opt/cordial/libown.so (deleted)",
            "/memfd:jit.so (deleted)",
            "/home/sam/notes.txt",
        ]
        .map(map)
        .concat();
        assert_eq!(
            line(&maps, &["/opt/cordial/".to_owned()]),
            "overlays loaded: MangoHud, Steam overlay; other non-system libraries: 1"
        );
        assert_eq!(line("", &[]), "overlays loaded: none; other non-system libraries: 0");
    }
}
