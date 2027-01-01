//! Browser bridge allowlist. Only command names and session state cross the
//! boundary here. Credentials, object documents and tickets stay in the host.
#[cfg(target_family = "wasm")]
use wasm_bindgen::prelude::*;

#[cfg_attr(target_family = "wasm", wasm_bindgen)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BrowserRule {
    Deny,
    Basic,
    Operation,
    CancelLogin,
    InspectVolume,
    Reveal,
    Forward,
    Edit,
}

#[cfg_attr(target_family = "wasm", wasm_bindgen(js_name = browserCommand))]
pub fn command(mode: &str, name: &str, connected: bool) -> BrowserRule {
    use BrowserRule::*;
    let local = mode == "localWeb";
    match mode {
        "volume" if cfg!(feature = "volume-browser") => {
            return match name {
                "claimVolume" | "extendVolume" | "endVolume" => Operation,
                _ => Deny,
            };
        }
        "localWeb" | "hosted" => {}
        _ => return Deny,
    }
    match name {
        "capabilities" | "sources" | "projects" | "clusters" | "kinds" | "details" | "events"
        | "disconnect" => Basic,
        "connect" => Operation,
        "localChoices" if local => Basic,
        "oidcInfo" | "activateAdc" | "signInStatus" | "signInCancel" | "oidcSet" if local => {
            Operation
        }
        "saveConnection" | "editConnection" | "removeConnection" if local && connected => Operation,
        "forget" | "oidcBegin" | "oidcStatus" | "oidcRetrySave" if local && !connected => Operation,
        "oidcCancel" if local => CancelLogin,
        "logout" if !local && !connected => Operation,
        "revealSecret" if connected => Reveal,
        "inspectVolume" if cfg!(feature = "volume-browser") && connected => InspectVolume,
        "inspectReleasedVolume" | "createVolumePriority"
            if cfg!(feature = "volume-browser") && local && connected =>
        {
            InspectVolume
        }
        "startVolume" if cfg!(feature = "volume-browser") && connected => Operation,
        "startForward" | "listForwards" | "stopForward"
            if cfg!(feature = "port-forwards") && local && connected =>
        {
            Forward
        }
        "shellInput" | "shellResize" | "shellClose" if cfg!(feature = "pod-shells") && local => {
            Operation
        }
        "fileAccess" if cfg!(feature = "pod-files") => Operation,
        "beginYaml" | "reviewYaml" | "acceptYamlCurrent" | "backToYaml" | "cancelYaml"
        | "applyYaml"
            if cfg!(feature = "yaml-edits") =>
        {
            Edit
        }
        "readDeploymentScale"
        | "checkDeploymentRestart"
        | "checkDeploymentScale"
        | "checkDeploymentDelete"
        | "restartDeployment"
        | "scaleDeployment"
        | "deleteDeployment"
        | "readStatefulSetScale"
        | "checkStatefulSetRestart"
        | "checkStatefulSetScale"
        | "checkStatefulSetDelete"
        | "restartStatefulSet"
        | "scaleStatefulSet"
        | "deleteStatefulSet"
            if cfg!(feature = "workload-actions") =>
        {
            Operation
        }
        _ => Deny,
    }
}

#[cfg_attr(target_family = "wasm", wasm_bindgen(js_name = browserSubscription))]
pub fn subscription(mode: &str, name: &str, pages: bool) -> bool {
    match mode {
        "volume" => {
            cfg!(feature = "volume-browser")
                && !pages
                && matches!(name, "volumeRead" | "volumeStatus")
        }
        "localWeb" | "hosted" => match name {
            "view" | "namespaces" => true,
            "podFiles" => cfg!(feature = "pod-files") && !pages,
            "podShell" => cfg!(feature = "pod-shells") && mode == "localWeb" && !pages,
            "podLogs" | "podUsage" | "clusterInfo" | "routes" | "flux" | "fluxGraph"
            | "workloads" | "podMetrics" | "podHistory" | "clusterHistory" => !pages,
            _ => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{BrowserRule::*, command, subscription};

    #[test]
    fn only_a_live_main_window_has_general_access() {
        for mode in ["volume", "signedOut", "unknown"] {
            assert_eq!(command(mode, "sources", false), Deny);
            assert_eq!(command(mode, "revealSecret", true), Deny);
            assert!(!subscription(mode, "view", true));
        }
        for mode in ["localWeb", "hosted"] {
            assert_eq!(command(mode, "sources", false), Basic);
            assert_eq!(command(mode, "revealSecret", false), Deny);
            assert_eq!(command(mode, "revealSecret", true), Reveal);
            assert_eq!(command(mode, "claimVolume", true), Deny);
            assert_eq!(command(mode, "unknown", true), Deny);
            assert!(subscription(mode, "namespaces", true));
            assert!(subscription(mode, "view", false));
            assert!(subscription(mode, "podLogs", false));
            assert!(!subscription(mode, "podLogs", true));
            assert!(!subscription(mode, "volumeRead", false));
            assert!(!subscription(mode, "unknown", false));
        }
    }

    #[test]
    fn session_mode_and_connection_limit_profile_changes() {
        for name in [
            "oidcBegin",
            "saveConnection",
            "oidcCancel",
            "listForwards",
            "shellInput",
            "inspectReleasedVolume",
        ] {
            for active in [true, false] {
                assert_eq!(command("hosted", name, active), Deny);
            }
        }
        assert_eq!(command("hosted", "logout", false), Operation);
        assert_eq!(command("hosted", "logout", true), Deny);
        assert_eq!(command("localWeb", "logout", false), Deny);
        assert_eq!(command("localWeb", "oidcBegin", false), Operation);
        assert_eq!(command("localWeb", "oidcBegin", true), Deny);
        assert_eq!(command("localWeb", "oidcCancel", true), CancelLogin);
        assert_eq!(command("localWeb", "saveConnection", false), Deny);
        assert_eq!(command("localWeb", "saveConnection", true), Operation);
    }

    #[test]
    fn optional_commands_and_streams_follow_the_compiled_features() {
        for (name, enabled, rule) in [
            ("listForwards", cfg!(feature = "port-forwards"), Forward),
            (
                "inspectVolume",
                cfg!(feature = "volume-browser"),
                InspectVolume,
            ),
            ("shellInput", cfg!(feature = "pod-shells"), Operation),
            ("fileAccess", cfg!(feature = "pod-files"), Operation),
            ("reviewYaml", cfg!(feature = "yaml-edits"), Edit),
            (
                "restartDeployment",
                cfg!(feature = "workload-actions"),
                Operation,
            ),
            (
                "checkStatefulSetDelete",
                cfg!(feature = "workload-actions"),
                Operation,
            ),
        ] {
            assert_eq!(
                command("localWeb", name, true),
                if enabled { rule } else { Deny },
                "{name}"
            );
        }
        for (mode, name, enabled) in [
            ("localWeb", "podShell", cfg!(feature = "pod-shells")),
            ("hosted", "podShell", false),
            ("hosted", "podFiles", cfg!(feature = "pod-files")),
            ("volume", "volumeRead", cfg!(feature = "volume-browser")),
        ] {
            assert_eq!(subscription(mode, name, false), enabled);
            assert!(!subscription(mode, name, true));
        }
        assert_eq!(
            command("volume", "claimVolume", false) != Deny,
            cfg!(feature = "volume-browser")
        );
    }
}
