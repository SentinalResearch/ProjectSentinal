//! Configuration behaviour tests.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use daemon::config::{ConfigError, DaemonConfig};
use std::path::Path;

#[test]
fn defaults_bind_only_to_loopback() {
    let config = DaemonConfig::from_toml("", Path::new("/home/tester")).unwrap();

    assert_eq!(config.bind.to_string(), "127.0.0.1:7420");
    assert_eq!(config.scrollback_lines, 10_000);
    assert_eq!(config.attach_history_lines, 2_000);
    assert_eq!(
        config.data_dir,
        Path::new("/home/tester/.local/share/terminal-agent")
    );
    assert_eq!(
        config.token_file,
        Path::new("/home/tester/.config/terminal-agent/token")
    );
    assert_eq!(
        config.auth_file,
        Path::new("/home/tester/.config/terminal-agent/auth.json")
    );
    assert_eq!(
        config.local_socket,
        Path::new("/home/tester/.local/share/terminal-agent/run/sentinald.sock")
    );
    assert!(config.packages.is_none());
    assert!(config.control_read_model);
}

#[test]
fn control_read_model_can_be_disabled_without_changing_other_defaults() {
    let config =
        DaemonConfig::from_toml("control_read_model = false\n", Path::new("/home/tester")).unwrap();

    assert!(!config.control_read_model);
    assert_eq!(config.bind.to_string(), "127.0.0.1:7420");
}

#[test]
fn configured_values_are_loaded() {
    let text = r#"
bind = "127.0.0.1:9000"
data_dir = "/var/tmp/terminal-agent"
scrollback_lines = 25
attach_history_lines = 7
token_file = "/var/tmp/terminal-agent.token"
auth_file = "/var/tmp/terminal-agent-auth.json"
local_socket = "/var/tmp/sentinald.sock"
"#;

    let config = DaemonConfig::from_toml(text, Path::new("/unused")).unwrap();

    assert_eq!(config.bind.to_string(), "127.0.0.1:9000");
    assert_eq!(config.scrollback_lines, 25);
    assert_eq!(config.attach_history_lines, 7);
    assert_eq!(config.data_dir, Path::new("/var/tmp/terminal-agent"));
    assert_eq!(
        config.auth_file,
        Path::new("/var/tmp/terminal-agent-auth.json")
    );
    assert_eq!(config.local_socket, Path::new("/var/tmp/sentinald.sock"));
}

#[test]
fn linux_runtime_directory_is_preferred_when_injected() {
    let config = DaemonConfig::from_toml_with_runtime(
        "",
        Path::new("/home/tester"),
        Some(Path::new("/run/user/1000")),
    )
    .unwrap();
    let expected = if cfg!(target_os = "macos") {
        Path::new("/home/tester/.local/share/terminal-agent/run/sentinald.sock")
    } else {
        Path::new("/run/user/1000/sentinal/sentinald.sock")
    };
    assert_eq!(config.local_socket, expected);
}

#[test]
fn ipv4_unspecified_bind_is_refused() {
    let error =
        DaemonConfig::from_toml("bind = \"0.0.0.0:7420\"", Path::new("/home/tester")).unwrap_err();

    assert!(matches!(error, ConfigError::UnsafeBind(ref address) if address == "0.0.0.0:7420"));
    assert!(error.to_string().contains("0.0.0.0:7420"));
}

#[test]
fn ipv6_unspecified_bind_is_refused() {
    let error =
        DaemonConfig::from_toml("bind = \"[::]:7420\"", Path::new("/home/tester")).unwrap_err();

    assert!(matches!(error, ConfigError::UnsafeBind(address) if address == "[::]:7420"));
}

#[test]
fn private_lan_bind_is_refused() {
    let error = DaemonConfig::from_toml("bind = \"192.168.1.20:7420\"", Path::new("/home/tester"))
        .unwrap_err();

    assert!(matches!(error, ConfigError::UnsafeBind(address) if address == "192.168.1.20:7420"));
}

#[test]
fn tailscale_ipv4_bind_is_allowed() {
    let config =
        DaemonConfig::from_toml("bind = \"100.100.10.20:7420\"", Path::new("/home/tester"))
            .unwrap();

    assert_eq!(config.bind.to_string(), "100.100.10.20:7420");
}

#[test]
fn tailscale_ipv6_bind_is_allowed() {
    let config = DaemonConfig::from_toml(
        "bind = \"[fd7a:115c:a1e0::1]:7420\"",
        Path::new("/home/tester"),
    )
    .unwrap();

    assert_eq!(config.bind.to_string(), "[fd7a:115c:a1e0::1]:7420");
}

#[test]
fn package_service_loads_only_on_loopback_https_tailnet_name() {
    let config = DaemonConfig::from_toml(
        r#"
[packages]
enabled = true
listen = "127.0.0.1:7422"
directory = "/srv/sentinal/packages"
public_base_url = "https://sentinal-control.example.ts.net"
max_artifact_bytes = 1048576
web_root = "/opt/sentinal/web"
"#,
        Path::new("/home/tester"),
    )
    .unwrap();

    let packages = config.packages.unwrap();
    assert_eq!(packages.listen.to_string(), "127.0.0.1:7422");
    assert_eq!(packages.directory, Path::new("/srv/sentinal/packages"));
    assert_eq!(
        packages.public_base_url,
        "https://sentinal-control.example.ts.net"
    );
    assert_eq!(packages.max_artifact_bytes, 1_048_576);
    assert_eq!(
        packages.web_root,
        Some(Path::new("/opt/sentinal/web").into())
    );
}

#[test]
fn package_service_refuses_non_loopback_listener() {
    let error = DaemonConfig::from_toml(
        r#"
[packages]
enabled = true
listen = "100.100.10.20:7422"
directory = "/srv/sentinal/packages"
public_base_url = "https://sentinal-control.example.ts.net"
"#,
        Path::new("/home/tester"),
    )
    .unwrap_err();

    assert!(
        matches!(error, ConfigError::UnsafePackageBind(ref value) if value == "100.100.10.20:7422")
    );
}

#[test]
fn package_service_refuses_plain_http_and_non_tailnet_names() {
    for url in [
        "http://sentinal-control.example.ts.net",
        "https://192.168.1.20",
        "https://sentinal.example.com",
        "https://user:secret@sentinal-control.example.ts.net",
        "https://sentinal-control.example.ts.net/path",
    ] {
        let text = format!(
            r#"
[packages]
enabled = true
directory = "/srv/sentinal/packages"
public_base_url = "{url}"
"#
        );
        let error = DaemonConfig::from_toml(&text, Path::new("/home/tester")).unwrap_err();
        assert!(
            matches!(error, ConfigError::InvalidPackageUrl { .. }),
            "{url}: {error}"
        );
    }
}

#[test]
fn disabled_package_section_does_not_require_service_fields() {
    let config =
        DaemonConfig::from_toml("[packages]\nenabled = false\n", Path::new("/home/tester"))
            .unwrap();

    assert!(config.packages.is_none());
}

// ---- Milestone 4.0 ------------------------------------------------------------

#[test]
fn enrollment_files_default_beside_the_token() {
    let config = DaemonConfig::from_toml("", Path::new("/home/me")).unwrap();
    assert_eq!(
        config.identity_file,
        Path::new("/home/me/.config/terminal-agent/machine-id.json")
    );
    assert_eq!(
        config.link_file,
        Path::new("/home/me/.config/terminal-agent/link.json")
    );
    assert_eq!(
        config.control_credentials_file,
        Path::new("/home/me/.config/terminal-agent/machine-credentials.json")
    );
    assert!(config.allowed_origins.is_empty(), "secure by default");
    assert!(!config.development);
    assert!(!config.behind_tailscale_serve);
    assert!(config.control.is_none());
}

#[test]
fn control_section_needs_a_valid_public_url() {
    let config = DaemonConfig::from_toml(
        "[control]\nenabled = true\npublic_url = \"https://sentinal-control.example.ts.net\"\n",
        Path::new("/home/me"),
    )
    .unwrap();
    let control = config.control.unwrap();
    assert_eq!(
        control.public_url,
        "https://sentinal-control.example.ts.net"
    );
    assert_eq!(control.heartbeat_interval_ms, 30_000);

    for bad in [
        "[control]\nenabled = true\n",
        "[control]\nenabled = true\npublic_url = \"http://100.64.0.1:7420\"\n",
        "[control]\nenabled = true\npublic_url = \"https://evil.com\"\n",
    ] {
        assert!(
            DaemonConfig::from_toml(bad, Path::new("/home/me")).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn development_permits_http_control_urls_and_short_heartbeats() {
    let config = DaemonConfig::from_toml(
        "development = true\n[control]\nenabled = true\npublic_url = \"http://127.0.0.1:7421\"\nheartbeat_interval_ms = 500\n",
        Path::new("/home/me"),
    )
    .unwrap();
    assert_eq!(config.control.unwrap().heartbeat_interval_ms, 500);
    let production = DaemonConfig::from_toml(
        "[control]\nenabled = true\npublic_url = \"https://c.example.ts.net\"\nheartbeat_interval_ms = 500\n",
        Path::new("/home/me"),
    );
    assert!(production.is_err(), "short heartbeats are development-only");
}

#[test]
fn allowed_origins_are_exact_and_refuse_wildcards() {
    let config = DaemonConfig::from_toml(
        "allowed_origins = [\"https://sentinal-control.example.ts.net\"]\n",
        Path::new("/home/me"),
    )
    .unwrap();
    assert_eq!(
        config.allowed_origins,
        vec!["https://sentinal-control.example.ts.net".to_string()]
    );
    for bad in [
        "*",
        "null",
        "https://*.example.ts.net",
        "https://c.example.ts.net/",
        "https://c.example.ts.net/path",
        "https://user@c.example.ts.net",
        "https://c.example.ts.net?x",
        "c.example.ts.net",
        "http://100.64.0.1:5173",
    ] {
        let text = format!("allowed_origins = [\"{bad}\"]\n");
        assert!(
            DaemonConfig::from_toml(&text, Path::new("/home/me")).is_err(),
            "{bad}"
        );
    }
    let development = DaemonConfig::from_toml(
        "development = true\nallowed_origins = [\"http://100.64.0.1:5173\"]\n",
        Path::new("/home/me"),
    )
    .unwrap();
    assert_eq!(
        development.allowed_origins,
        vec!["http://100.64.0.1:5173".to_string()]
    );
}

#[test]
fn storage_limits_default_and_can_be_tightened_but_not_zeroed() {
    use daemon::storage::{
        DEFAULT_HISTORY_MAX_AGE_DAYS, DEFAULT_SESSION_LOG_MAX_AGE_DAYS,
        DEFAULT_SESSION_LOG_MAX_BYTES,
    };
    let defaults = DaemonConfig::from_toml("", Path::new("/home/tester")).unwrap();
    assert_eq!(
        defaults.storage.session_log_max_bytes,
        DEFAULT_SESSION_LOG_MAX_BYTES
    );
    assert_eq!(
        defaults.storage.session_log_max_age_days,
        DEFAULT_SESSION_LOG_MAX_AGE_DAYS
    );
    assert_eq!(
        defaults.storage.history_max_age_days,
        DEFAULT_HISTORY_MAX_AGE_DAYS
    );

    let tight = DaemonConfig::from_toml(
        "[storage]\nsession_log_max_bytes = 1073741824\nsession_log_max_age_days = 14\nhistory_max_age_days = 30\n",
        Path::new("/home/tester"),
    )
    .unwrap();
    assert_eq!(tight.storage.session_log_max_bytes, 1_073_741_824);
    assert_eq!(tight.storage.session_log_max_age_days, 14);
    assert_eq!(tight.storage.history_max_age_days, 30);

    for bad in [
        "[storage]\nsession_log_max_bytes = 0\n",
        "[storage]\nsession_log_max_age_days = 0\n",
        "[storage]\nhistory_max_age_days = 0\n",
    ] {
        assert!(matches!(
            DaemonConfig::from_toml(bad, Path::new("/home/tester")),
            Err(ConfigError::InvalidStorage(_))
        ));
    }
}

#[test]
fn control_display_name_is_optional_and_must_be_a_safe_name() {
    let base = "[control]\nenabled = true\npublic_url = \"https://c.example.ts.net\"\n";
    let config = DaemonConfig::from_toml(base, Path::new("/home/me")).unwrap();
    assert_eq!(config.control.unwrap().display_name, None);
    let named = format!("{base}display_name = \"  Owner's Sentinal \"\n");
    let config = DaemonConfig::from_toml(&named, Path::new("/home/me")).unwrap();
    assert_eq!(
        config.control.unwrap().display_name.as_deref(),
        Some("Owner's Sentinal")
    );
    for bad in [
        "\"\"",
        "\"x\\u001b[31m\"",
        &format!("\"{}\"", "n".repeat(65)),
    ] {
        let text = format!("{base}display_name = {bad}\n");
        assert!(
            matches!(
                DaemonConfig::from_toml(&text, Path::new("/home/me")),
                Err(ConfigError::InvalidControlName(_))
            ),
            "{bad}"
        );
    }
}

#[test]
fn iphone_notifications_need_every_apns_field_and_a_known_environment() {
    use daemon::push::apns::ApnsEnvironment;
    let base = "[control]\nenabled = true\npublic_url = \"https://c.example.ts.net\"\n";
    let config = DaemonConfig::from_toml(base, Path::new("/home/me")).unwrap();
    assert_eq!(config.control.unwrap().apns, None);
    let good = "[control.apns]\nkey_id = \"ABC123DEFG\"\nteam_id = \"TEAM123456\"\n\
                bundle_id = \"com.sentinalresearch.Sentinal\"\nenvironment = \"sandbox\"\n";
    let config = DaemonConfig::from_toml(&format!("{base}{good}"), Path::new("/home/me")).unwrap();
    let apns = config.control.unwrap().apns.unwrap();
    assert_eq!(apns.key_id, "ABC123DEFG");
    assert_eq!(apns.team_id, "TEAM123456");
    assert_eq!(apns.bundle_id, "com.sentinalresearch.Sentinal");
    assert_eq!(apns.environment, ApnsEnvironment::Sandbox);
    let production = good.replace("sandbox", "production");
    let config =
        DaemonConfig::from_toml(&format!("{base}{production}"), Path::new("/home/me")).unwrap();
    assert_eq!(
        config.control.unwrap().apns.unwrap().environment,
        ApnsEnvironment::Production
    );
    for bad in [
        good.replace("ABC123DEFG", "short"),
        good.replace("TEAM123456", "team-12345"),
        good.replace("com.sentinalresearch.Sentinal", "no spaces allowed"),
        good.replace("com.sentinalresearch.Sentinal", "nodot"),
        good.replace("sandbox", "staging"),
        good.replace("environment = \"sandbox\"\n", ""),
        good.replace("key_id = \"ABC123DEFG\"\n", ""),
    ] {
        assert!(
            matches!(
                DaemonConfig::from_toml(&format!("{base}{bad}"), Path::new("/home/me")),
                Err(ConfigError::InvalidApns(_)) | Err(ConfigError::Parse(_))
            ),
            "{bad}"
        );
    }
}

#[test]
fn completion_weights_default_and_can_be_tuned() {
    use protocol::complete::CompletionWeights;
    let home = Path::new("/home/tester");
    let config = DaemonConfig::from_toml("", home).unwrap();
    assert_eq!(config.complete, CompletionWeights::default());
    let tuned = DaemonConfig::from_toml(
        "[complete]\nproject_bonus = 25\nhalf_life_days = 3.5\n",
        home,
    )
    .unwrap();
    assert_eq!(tuned.complete.project_bonus, 25.0);
    assert_eq!(tuned.complete.half_life_days, 3.5);
    assert_eq!(
        tuned.complete.cwd_bonus,
        CompletionWeights::default().cwd_bonus
    );
    for bad in [
        "[complete]\nhalf_life_days = 0\n",
        "[complete]\ncwd_bonus = -1\n",
        "[complete]\nnot_a_weight = 1\n",
    ] {
        assert!(DaemonConfig::from_toml(bad, home).is_err(), "{bad}");
    }
}

#[test]
fn config_dir_moves_every_credential_and_settings_file_away_from_home() {
    // A dev environment shares this Machine's HOME. If any of these stayed under it, the
    // dev daemon would log in to the real control as this Machine.
    let root = std::env::temp_dir().join(format!("sentinal-config-dir-{}", std::process::id()));
    let home = root.join("home");
    let own = root.join("dev");
    let text = format!(
        "bind = \"127.0.0.1:7520\"\ndata_dir = \"{}\"\nconfig_dir = \"{}\"\n",
        root.join("data").display(),
        own.display()
    );
    let config = DaemonConfig::from_toml(&text, &home).unwrap();
    assert_eq!(config.config_dir, own);
    for path in [
        &config.token_file,
        &config.auth_file,
        &config.notify_file,
        &config.identity_file,
        &config.link_file,
        &config.control_credentials_file,
    ] {
        assert!(
            path.starts_with(&own),
            "{} escaped config_dir",
            path.display()
        );
    }
}

fn isolated_toml(root: &Path, extra: &str) -> String {
    format!(
        "isolated = true\ndata_dir = \"{}\"\nconfig_dir = \"{}\"\n{extra}",
        root.join("data").display(),
        root.join("config").display()
    )
}

#[test]
fn an_isolated_daemon_starts_only_with_its_own_paths() {
    let home = Path::new("/home/tester");
    let own = Path::new("/home/tester/.local/share/sentinal-dev");
    let config = DaemonConfig::from_toml(&isolated_toml(own, ""), home).unwrap();
    assert!(config.isolated);
    assert!(config.link_file.starts_with(own));

    // No explicit directories: every default would be the installed Sentinal's.
    assert!(DaemonConfig::from_toml("isolated = true", home).is_err());

    // One real credential path is enough to refuse, however it got there.
    for extra in [
        "link_file = \"/home/tester/.config/terminal-agent/link.json\"\n",
        "identity_file = \"/home/tester/.config/terminal-agent/machine-id.json\"\n",
        "token_file = \"/home/tester/.config/terminal-agent/token\"\n",
        "control_credentials_file = \"/home/tester/.local/share/terminal-agent/c.json\"\n",
    ] {
        let error = DaemonConfig::from_toml(&isolated_toml(own, extra), home).unwrap_err();
        assert!(error.to_string().contains("isolated"), "{error}");
    }
    let real_data = "isolated = true\ndata_dir = \"/home/tester/.local/share/terminal-agent\"\nconfig_dir = \"/tmp/x\"\n";
    assert!(DaemonConfig::from_toml(real_data, home).is_err());
    let real_config = "isolated = true\ndata_dir = \"/tmp/x\"\nconfig_dir = \"/home/tester/.config/terminal-agent\"\n";
    assert!(DaemonConfig::from_toml(real_config, home).is_err());
}

#[test]
fn production_is_not_isolated_by_default() {
    let config = DaemonConfig::from_toml("", Path::new("/home/tester")).unwrap();
    assert!(!config.isolated);
}
