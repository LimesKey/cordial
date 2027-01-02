//! What the log says when the computer has a controller and Cordial reads none.
//! sysfs shows every input device, even in a sandbox with no `/dev/input`, so the
//! two can be compared.

use std::sync::Mutex;

use super::{declares_a_gamepad_button, js_node, visible_nodes};

/// Look for a controller that is not being read, and say why once. Called on each
/// scan that leaves Cordial with no pad.
///
/// It lists one directory until the devices have been the same for two scans, so
/// that a pad whose `js` node is a moment behind its event node is not reported.
pub(super) fn explain() {
    static LAST: Mutex<(Vec<String>, bool)> = Mutex::new((Vec::new(), false));
    let Ok(entries) = std::fs::read_dir("/sys/class/input") else { return };
    let mut devices: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    devices.sort_unstable();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 != devices {
        *last = (devices, false);
        return;
    }
    if std::mem::replace(&mut last.1, true) {
        return;
    }
    let open = |node| std::fs::File::open(format!("/dev/input/js{node}")).map(drop);
    if let Some(why) = reason(&devices, &visible_nodes(), is_a_controller, open) {
        tracing::warn!(target: "input::gamepad", "{why}; see docs/controllers.md");
    }
}

fn is_a_controller(device: &str) -> bool {
    std::fs::read_to_string(format!("/sys/class/input/{device}/device/capabilities/key"))
        .is_ok_and(|mask| declares_a_gamepad_button(&mask))
}

/// Why none of the controllers among `devices` is being read, or `None` if there
/// is no controller there.
fn reason(
    devices: &[String],
    visible: &[i32],
    is_a_controller: impl Fn(&str) -> bool,
    open: impl Fn(i32) -> std::io::Result<()>,
) -> Option<String> {
    let nodes: Vec<i32> = devices.iter().filter_map(|d| js_node(d)).collect();
    if nodes.is_empty() {
        let pad = devices.iter().find(|d| d.starts_with("event") && is_a_controller(d))?;
        return Some(format!(
            "a controller is connected ({pad}), but it has no /dev/input/js device, which is what Cordial reads. \
             The joydev kernel module is probably not loaded: try `sudo modprobe joydev`"
        ));
    }
    nodes.into_iter().filter(|n| is_a_controller(&format!("js{n}"))).find_map(|n| {
        if !visible.contains(&n) {
            return Some(format!(
                "a controller is connected, but /dev/input/js{n} is hidden from Cordial. In the Flatpak, allow it \
                 with `flatpak override --user --device=input io.github.luohoa97.Cordial`"
            ));
        }
        open(n).err().map(|e| format!("a controller is connected, but /dev/input/js{n} cannot be opened: {e}"))
    })
}

#[cfg(test)]
mod tests {
    use super::reason;
    use std::io::{Error, ErrorKind};

    fn why(devices: &[&str], visible: &[i32], pads: &[&str], open: fn(i32) -> std::io::Result<()>) -> Option<String> {
        let devices: Vec<String> = devices.iter().map(|d| d.to_string()).collect();
        reason(&devices, visible, |d| pads.contains(&d), open)
    }

    #[test]
    fn each_way_of_not_reading_a_connected_pad_is_named() {
        let ok = |_| Ok(());
        let hidden = why(&["event3", "js0"], &[], &["event3", "js0"], ok).unwrap();
        assert!(hidden.contains("js0 is hidden") && hidden.contains("--device=input"), "{hidden}");

        let no_joydev = why(&["event3", "event9", "mouse0"], &[], &["event9"], ok).unwrap();
        assert!(no_joydev.contains("event9") && no_joydev.contains("modprobe joydev"), "{no_joydev}");

        let denied =
            why(&["js2"], &[2], &["js2"], |_| Err(Error::new(ErrorKind::PermissionDenied, "not allowed"))).unwrap();
        assert!(denied.contains("js2 cannot be opened: not allowed"), "{denied}");
    }

    /// Most people have no controller, and a mouse can have a `js` node.
    #[test]
    fn a_computer_without_a_controller_is_told_nothing() {
        assert_eq!(why(&["event0", "mouse0"], &[], &[], |_| Ok(())), None);
        assert_eq!(why(&["event0", "js0"], &[0], &[], |_| Ok(())), None);
        assert_eq!(why(&["js0"], &[0], &["js0"], |_| Ok(())), None, "readable, so the next scan has it");
    }
}
